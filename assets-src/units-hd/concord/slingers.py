"""Grubfolk Slingers: herders who hire out by the season. Team shoulder cape, linen coif and leather headband, fleece jerkin, bare knees, a bag of
stones and a staff sling, held where the Auditors hold their crossbow."""
from grubfolk import *
mats.SPEC['fleece'] = dict(mats.SPEC['fur'], base='#7d5a36', dark='#4a321c', var=14, edge='#b59468', edged=.5)
U, M = start('Grubfolk Slingers', 'grubfolk-slingers', .32, .62, .38, {'head/head-oval': .5, 'chin/chin-width-decr': .3}, (.84, .69, .58), militia=False)
D = nz(np.array([.03, -.20, .98])); PR, PL = np.array([-.045, 1.150, .125]), np.array([-.036, 1.092, .410])
M.grip('R', 'Weapon', PR, D, 'Auditor_Idle'); M.grip('L', 'Weapon', PL, D, 'Auditor_Idle')
M.head(stubble=.25, low=1.455); M.hair()
for s in 'LR': M.hand(s); M.forearm(s); M.sleeve(s, 'linen', x1=.385, r1=.062, cuffmat='linen')
M.shirt('linen', low=.90, neck=1.505, arm=.172); skirt(U, M, 'linen', low=.76, out=.050); M.trousers('wool_grey', y1=.375, rk=.084, r1=.058); M.boots(mat='hide', r=.070, top=.41)
# fleece jerkin, open in front
V, F = M.trunk; a = np.arctan2(V[:, 0], V[:, 2] - .035); y = V[:, 1]; keep = (np.abs(a) > .16 + .5 * smooth(y, 1.25, 1.46)) & (y > .955) & (.215 - .092 * smooth(y, 1.21, 1.35) - np.abs(V[:, 0]) > 0) & (y < 1.462); f = np.asarray(F); f = f[keep[f].all(1)]; us = np.unique(f); re = np.full(len(V), -1); re[us] = np.arange(len(us)); WV = (V + nz((V - [0, 1.2, .035]) * [1, .1, 1]) * .020)[us]; WV, WF, _ = modded(WV, re[f], [('SMOOTH', dict(factor=.5, iterations=8))]); WV, WF = soften(WV, WF, 30); WV = WV + nz((WV - [0, 1.2, .035]) * [1, .1, 1]) * (.010 * np.abs(fbm(WV, 42, 3, 3)))[:, None]; U.add('Fleece', (WV, WF), 'fleece', M.wt(M.m.arm < .5), 1300, sheet=True, th=.012, imp=1.4)
belt(U, M, 'leather', off=.040); cape(U, M, 'team', low=1.34, wide=.255, deep=.178, notch=.075, seed=3); collar(U, 'team', r=.094, k=1.0)
# headband with a knot and tails behind
hy = M.eye[0][1] + .052; rr = [np.stack([np.sin(T_) * (.0905 + d), hy + dy - .010 * np.cos(T_), .046 + np.cos(T_) * (.110 + d)], 1) for dy, d in ((.017, -.004), (.014, .006), (-.014, .006), (-.017, -.004))]; V, F = grid(np.array(rr), True); V, F = axial(V, F); U.add('Headband', (V, F), 'team', 'Head', 220, sheet=True, th=.004, imp=1.8, g2=('Headband', 'hull', 24), g3=('Headband', 'hull', 12))
for k, x in enumerate((-.02, .025)): band(U, f'BandTail{k}', bez([(x * .2, hy + .010, -.068), (x, hy - .02, -.105), (x * 2, hy - .08, -.120), (x * 2.6, hy - .15 - .03 * k, -.118)], 12), np.interp(np.linspace(0, 1, 12), [0, .3, 1], [.008, .015, .017]), 'team', 'Head', 80, up=lambda i, q: np.array([.2, .2, -1.]), puff=.004, seed=k, imp=1.6, g3=('drop',))
# stone bag on a shoulder strap, stones showing
bg = loft([np.stack([np.sin(T_) * .082 * k, np.full(72, yy), np.cos(T_) * .060 * k], 1) for yy, k in ((-.115, .35), (-.105, .72), (-.070, 1.0), (-.010, 1.06), (.040, .92), (.065, .80), (.072, .74))]); bc = np.array([-.205, .905, .040]); bg = (cloth.puff(bg[0], .012, 14, 3), bg[1]); U.add('Bag', (bg[0] + bc, bg[1]), 'canvas', 'Hips', 260, imp=1.4, g2=('Bag', 'hull', 24), g3=('Bag', 'hull', 10)); rg = np.random.default_rng(4)
U.add('Stones', join(*[(lambda b: (b[0] + .004 * fbm(b[0], 60, 2, i)[:, None], b[1]))(ball(bc + [np.sin(i * 1.3) * .035, .078 + .012 * (i % 3), np.cos(i * 1.3) * .026], .021 + .004 * rg.random(), 10, 7)) for i in range(7)]), 'stone', 'Hips', 200, imp=1.3, g2=('Bag', 'hull', 24), g3=('drop',))
st = np.array([(.02, 1.47, .165), (.09, 1.40, .175), (.02, 1.25, .195), (-.10, 1.10, .180), (-.185, .985, .085)])[1:]; band(U, 'BagStrap', bez([tuple(q) for q in st], 26), np.full(26, .017), 'leather', M.wt(M.m.arm < .5), 160, up=lambda i, q: nz(q - np.array([0, q[1], .035])), imp=1.3, g3=('drop',))
# staff sling: pole through both hands, cords and a loaded pouch at the far end
at = lambda m: tf(m, along(D), PR); s = np.linspace(-.10, .98, 24); U.add('Staff', at(tube(np.stack([.004 * np.sin(s * 4), s, .003 * np.sin(s * 5 + 1)], 1), np.interp(s, [-.10, .98], [.0180, .0140]), 12)), 'wood', 'Weapon', 260, dens=.8, imp=1.6, g2=('staff', 'prism', 5), g3=('staff', 'prism', 4))
for nm, y0, y1 in (('WrapA', -.06, .07), ('WrapB', .24, .36), ('WrapC', .90, .965)): U.add(nm, at(tube([(0, q, 0) for q in np.linspace(y0, y1, 14)], .0195 + .0012 * (np.arange(14) % 2), 12)), 'leather' if nm != 'WrapC' else 'team', 'Weapon', 90, g2=('drop',), g3=('drop',))
tip = PR + D * .965; pc = tip + [0, -.235, .010]
U.add('Cords', join(*[tube(bez([tuple(tip + [x * .2, 0, 0]), tuple(tip + [x * 1.6, -.09, .01]), tuple(pc + [x * 1.5, .06, 0]), tuple(pc + [x, .004, 0])], 14), .0045, 6) for x in (-.030, .030)]), 'linen', 'Weapon', 140, imp=2, g2=None, g3=('drop',))
P_ = np.array([[(np.sin(q) * .046 * np.cos(v), -.034 * np.cos(q) * np.cos(v) + .004, .040 * np.sin(v)) for q in np.linspace(-1.5, 1.5, 13)] for v in np.linspace(-1.3, 1.3, 11)]); V, F = grid(P_); V, F = outward(V, F, (0, .03, 0)); U.add('SlingPouch', (V + pc, F), 'leather', 'Weapon', 130, sheet=True, th=.005, imp=1.8, g2=('Load', 'hull', 20), g3=('drop',)); b = ball((0, 0, 0), .031, 14, 10); U.add('Shot', (b[0] * (1 + .12 * fbm(b[0], 40, 2, 2))[:, None] + pc, b[1]), 'stone', 'Weapon', 70, imp=1.8, g2=('Load', 'hull', 20), g3=('drop',))
if __name__ == '__main__': U.build(sys.argv[1] if len(sys.argv) > 1 else '/tmp/cc/out/grubfolk-slingers')
