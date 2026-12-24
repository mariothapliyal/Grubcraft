"""Village Guard: farm hands who turned out with what hangs in the barn. Felt cap, team hood-cape, quilted linen coat, wicker shield, pitchfork."""
from grubfolk import *
U, M = start('Village Guard', 'village-guard', .50, .60, .52, {'head/head-round': .5, 'nose/nose-width1-incr': .4}, (.86, .72, .62))
M.head(stubble=.5); M.hair(top=1.745); M.tache(w=.044, r=.0075)
for s in 'LR': M.hand(s); M.forearm(s); M.sleeve(s, 'quilt', x1=.40, r1=.062, cuffmat='wool_brown')
M.shirt('quilt', low=.90, neck=1.505, arm=.172, off=.022); quilt(U, 'Shirt'); skirt(U, M, 'quilt', low=.74, out=.060, folds=15, wave=.007, off=.030); M.trousers('wool_brown', y1=.295, rk=.090, r1=.060); M.boots(mat='hide', r=.074, top=.33)
belt(U, M, 'leather_dark', off=.034); pouch(U, (.176, .945, .085), 65)
cape(U, M, 'team', low=1.31, wide=.285, clear=.068); collar(U, 'team', r=.098, k=1.15)
# slouched felt cap with a rolled brim
pr = [(.002, .150), (.040, .148), (.078, .130), (.104, .095), (.112, .055), (.108, .015), (.104, -.005)]; V, F = spun(pr); k = smooth(V[:, 1], 1.80, 1.88); V = V + np.stack([.045 * k, -.022 * k, -.030 * k], 1); V = cloth.puff(V, .009, 16, 4); U.add('Cap', (V, F), 'wool_brown', 'Head', 620, sheet=True, th=.009, mods=[('SUBSURF', dict(levels=1))], imp=2, g2=('Cap', 'hull', 60), g3=('Cap', 'hull', 20))
q = np.linspace(0, 2 * np.pi, 12, endpoint=False); V, F = grid(np.array([np.stack([np.sin(T_) * (.114 + .017 * np.cos(p)) * .93, .004 + .022 * np.sin(p) + .008 * np.cos(T_ * 2) + 0 * T_, np.cos(T_) * (.114 + .017 * np.cos(p)) * 1.06], 1) for p in [*q, 0]]), True); V, F = fix(cloth.puff(V, .004, 30, 2), F); U.add('CapRoll', (V + HC, F), 'hide', 'Head', 360, imp=1.6, g3=('Cap', 'hull', 20))
# wicker shield: woven rows, a bound rim, a team-painted boss board
U.add('Wicker', tf(dish(.212, .045, ridges=13, rows=53), None, SC), 'wicker', 'Shield', 620, dens=1.1, imp=1.3, g2=('Board', 'hull', 60), g3=('Board', 'hull', 24)); U.add('Rim', tf(ring((0, 0, -.004), .212, .0125, (0, 0, 1), 56, 8), None, SC), 'hide', 'Shield', 480, g2=('drop',), g3=('drop',))
U.add('BossB', tf(dish(.095, .016, .010, 32, rows=6), None, SC + [0, 0, .042]), 'team', 'Shield', 150, imp=1.4, g3=('BossB', 'hull', 10)); U.add('Lash', join(*[tf(ball((0, 0, 0), .010, 8, 5), None, SC + [np.sin(p) * .078, np.cos(p) * .078, .050]) for p in np.arange(4) * np.pi / 2]), 'iron', 'Shield', 70, g2=('drop',), g3=('drop',)); handle(U)
# pitchfork: three iron tines on an ash pole
shaft(U, top=1.36); tn = [tube(bez([(x * .1, 1.36, 0), (x * .9, 1.375, .004), (x, 1.44, .010), (x * .96, 1.745 - (.03 if x else 0), -.004)], 18), np.interp(np.linspace(0, 1, 18), [0, .5, 1], [.0105, .0095, .002]), 8) for x in (-.095, .095)] + [tube([(0, 1.36, 0), (0, 1.50, .008), (0, 1.745, -.004)], [.0105, .0095, .002], 8)]
for i, q in enumerate(tn): U.add(f'Tine{i}', on_spear(q), 'iron', 'Weapon', 110, imp=2.4, g2=(f'tine{i}', 'prism', 4), g3=(f'tine{i}', 'prism', 3))
U.add('ForkBar', on_spear(box((0, 1.385, .004), (.19, .018, .018))), 'iron', 'Weapon', 12, imp=2, g2=('bar', 'hull', 8), g3=('bar', 'hull', 6)); U.add('Socket', on_spear(lathe([(.0170, 1.22), (.022, 1.225), (.021, 1.34), (.026, 1.365), (.014, 1.39)], 14)), 'iron', 'Weapon', 90, g2=('drop',), g3=('drop',))
if __name__ == '__main__': U.build(sys.argv[1] if len(sys.argv) > 1 else '/tmp/cc/out/village-guard')
