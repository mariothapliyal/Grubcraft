from body import *
import prism_lancers as PL
m = Model('the-refractor', OLD + 'the-refractor/the-refractor.glb'); m.budget = (24000, 9000, 2400, 500)
torso(m, .21, .135, seed=29, heart='glowviolet', hl=1.15); arms(m, (.054, .047), ('violet', 'frost'), seed=190, pauldron=1.1); legs(m, (.072, .057), ('violet', 'frost'), seed=290); yoke(m); PL.prism_head(m, 1.1, 331); team_shard(m)
for i, (n, r) in enumerate(((V(.6, .2, 1), .118), (V(-.6, .2, 1), .118), (V(0, .5, -1), .148))):                # the three lenses
    B = f'Float.Lens{i}'; c = m.at(B); x, y, z = frame(n, (0, 1, 0)); N = 12; q = lambda k, rr, h: c + (x * math.cos(2 * math.pi * k / N) + y * math.sin(2 * math.pi * k / N)) * rr + z * h
    m.gem(hull([q(k, r * .97, s * .004) for k in range(N) for s in (-1, 1)] + [q(k + .5, r * .66, s * .017) for k in range(N) for s in (-1, 1)] + [q(k * 2, r * .28, s * .025) for k in range(6) for s in (-1, 1)], 1000 + i, axis=y), 'violet' if i == 2 else 'clear', B, bev=.002, glow=1.1, crack=3, dens=1.2)
    m.ring(c, n, r, B, w=.026, t=.014, lod=2, sides=N, ref=(0, 1, 0), n=48, seed=1010 + i, opt=dict(engrave=.05)); m.ring(c, n, r + .010, B, w=.012, t=.010, mat='team', lod=3, sides=N, ref=(0, 1, 0), n=48, seed=1015 + i)
    for k in range(3): a = 2 * math.pi * k / 3 + .5; m.gem(crystal(c + (x * math.cos(a) + y * math.sin(a)) * (r + .008), x * math.cos(a) + y * math.sin(a), .060, .013, sides=5, tip=.5, base_tip=.0, seed=1020 + 5 * i + k), 'frost', B, bev=.002, lod=1, glow=.9, crack=1); came(m, B, [c + (x * math.cos(a) + y * math.sin(a)) * r * .97 + z * .010, c + (x * math.cos(a) + y * math.sin(a)) * r * .30 + z * .027], r=.0035, seed=1040 + 5 * i + k)
W = 'Wrist.R'; g0, g1 = V(-.53, 1.45, .14), V(-.85, 1.39, -.10); d = unit(g1 - g0); G = g0 + d * .08; f = wframe(G, G + d, V(0, 1, 0))
shaft(m, W, f, d, -.60, 1.07, .0245, ((-.115, -.045), (.045, .115), (.25, .42)), collars=(-.45, .50, .85))
for j, y in enumerate((.55, .80)):                          # ring lenses threaded on the lance
    N = 10; q = lambda k, rr, h: f(math.cos(2 * math.pi * k / N) * rr, y + h, math.sin(2 * math.pi * k / N) * rr)
    m.gem(hull([q(k, .066, s * .004) for k in range(N) for s in (-1, 1)] + [q(k, .034, s * .018) for k in range(0, N, 2) for s in (-1, 1)], 1060 + j, axis=V(0, 1, 0)), 'violet', W, bev=.002, lod=2, glow=1.2, crack=2); m.ring(f(0, y), d, .069, W, w=.018, t=.012, lod=2, sides=N, ref=V(0, 1, 0), n=30, seed=1065 + j)
fork_prongs(m, W, f, 1.03, .42, .066, r=.0125, base=.065, seed=1070, dens=1.); fork_prongs(m, W, lambda a, b, c=0.: f(c, b, a), 1.03, .26, .046, r=.008, base=.05, seed=1072, lod=1)
m.gem(crystal(f(0, 1.10), d, .38, .040, sides=6, tip=.42, base_tip=.2, seed=1080, ref=V(0, 1, 0)), 'violet', W, bev=.003, glow=1.7, crack=5, dens=1.2); m.gem(crystal(f(0, 1.22), d, .17, .016, sides=4, tip=.5, base_tip=.4, seed=1081), 'glowviolet', W, lod=0)
m.gem(crystal(f(0, -.58), -d, .16, .034, sides=6, tip=.5, base_tip=.25, seed=1090), 'violet', W, bev=.003, glow=.8); fist(m, W, G, d, .0255, V(-1, 0, 0), 'shadow', seed=1100)
if __name__ == '__main__': finish(m)
