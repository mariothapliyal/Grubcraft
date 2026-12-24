from body import *
m = Model('shardlings', OLD + 'shardlings/shardlings.glb')
torso(m, .22, .14, seed=3); arms(m, (.063, .054), seed=130, pauldron=1.05); legs(m, (.083, .064), seed=230); yoke(m); head(m, 'kite', 1.5, 'frost', 301); team_shard(m)
W = 'Wrist.R'; G = V(-.60, 1.43, .075); d = unit(V(.25, 0, .96)); f = wframe(G, G + d, V(0, 1, 0))
# the blade that grew where the hand was: a long wedge, a darker spine crystal, spurs at the root
m.gem(hull([f(a * .072, -.03, c * .020) for a in (-1, 1) for c in (-1, 1)] + [f(.084, .12), f(-.078, .16), f(.066, .50), f(-.060, .46), f(.012, .86), f(0, .10, .032), f(0, .10, -.032), f(.004, .52, .025), f(.004, .52, -.025)], 501, axis=d), 'frost', W, bev=.003, glow=1.3, crack=6, dens=1.2)
m.gem(crystal(f(0, -.05), d, .56, .034, sides=6, tip=.5, base_tip=.1, seed=502, ref=V(0, 1, 0)), 'shadow', W, bev=.003, lod=2, glow=1.)
for i, (a, y, L) in enumerate(((.05, .02, .22), (-.05, .05, .19), (.06, .10, .13), (-.058, .13, .12))): m.gem(crystal(f(a, y), d + V(0, 1, 0) * (.55 if a > 0 else -.55), L, .021, sides=5, tip=.45, base_tip=0, seed=505 + i), ('shadow', 'frost')[i % 2], W, bev=.002, lod=2 if i < 2 else 1, glow=.8)
for y, r, mt, w in ((-.045, .066, 'pewter', .030), (-.010, .072, 'team', .022), (.022, .074, 'pewter', .018)): m.ring(f(0, y), d, r, W, w=w, t=.012, ry=r * .62, mat=mt, sides=6, ref=V(0, 1, 0), lod=3 if mt == 'team' else 2, seed=520 + int(y * 1000))
joint(m, W, m.at(W) + V(-.006, 0, 0), .020, 530, ax=(1, 0, 0))
# buckler: a leaded glass shield on the left forearm
B = 'LowerArm.L'; c = V(.528, 1.437, .070); n = V(1, 0, 0); x, y, z = frame(n, (0, 1, 0)); R = .152
P = [c + (x * math.cos(a) + y * math.sin(a)) * R for a in np.arange(6) * math.pi / 3]
for i in range(6):                                          # six panes that rise to a boss
    a, b = P[i], P[(i + 1) % 6]; q = [a, b, c + (a - c) * .30 + n * .034, c + (b - c) * .30 + n * .034]
    m.gem(hull(q + [p - n * .014 for p in q], 540 + i), 'frost' if i % 2 else 'shadow', B, bev=.003, lod=2, glow=.6); came(m, B, [a + n * .004, c + (a - c) * .3 + n * .038], r=.006, seed=550 + i)
m.gem(hull(P + [c + (p - c) * .3 + n * .03 for p in P] + [p - n * .012 for p in P], 549), 'shadow', B); m.parts[-1].minlod = 3
m.ring(c, n, R, B, w=.022, t=.016, sides=6, ref=(0, 1, 0), lod=2, seed=556, n=36); m.ring(c, n, R * .90, B, w=.012, t=.012, mat='team', sides=6, ref=(0, 1, 0), lod=2, seed=557, n=36)
m.gem(crystal(c + n * .02, n, .065, .036, sides=6, tip=.6, base_tip=0, seed=558), 'cyan', B, bev=.003, lod=2); m.ring(c + n * .036, n, .046, B, w=.012, t=.010, sides=6, ref=(0, 1, 0), lod=1, seed=559)
if __name__ == '__main__': finish(m)
