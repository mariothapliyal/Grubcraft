from body import *
m = Model('the-hollow-bell', OLD + 'the-hollow-bell/the-hollow-bell.glb'); m.budget = (24000, 9000, 2400, 600)
torso(m, .23, .15, seed=31, heart='glowviolet', tassets=0, enamel=False); arms(m, (.058, .051), seed=170, pauldron=1.15); yoke(m); head(m, 'kite', 1.3, 'shadow', 309, light='glowviolet'); team_shard(m)
B = 'Hips'; z0 = .045; pr = [(.172, 1.00), (.196, .90), (.232, .74), (.300, .50), (.385, .34), (.492, .19)]; N = 12
P = lambda i, k, off=0.: V(math.sin(2 * math.pi * i / N) * (pr[k][0] + off), pr[k][1], z0 + math.cos(2 * math.pi * i / N) * (pr[k][0] + off))
for k in range(5):                                          # panes of cast glass between pewter ribs, like a bell made by a glazier
    for i in range(N):
        q = [P(i, k), P(i + 1, k), P(i, k + 1), P(i + 1, k + 1)]; n = unit((q[0] + q[1] + q[2] + q[3]) / 4 - V(0, (pr[k][1] + pr[k + 1][1]) / 2, z0)); mid = sum(q) / 4; u = unit(q[0] + q[1] - q[2] - q[3])
        h = [mid + (p - mid) * .985 for p in q]; h += [mid + (p - mid) * .70 + n * .013 for p in q] + [p - n * .024 for p in h]
        m.gem(hull(h, 900 + k * 20 + i, axis=u), ('frost', 'shadow', 'frost', 'violet', 'frost')[k] if (i + k) % 4 else 'shadow', B, bev=.003, lod=1, glow=1.25 if (i * 7 + k * 3) % 6 == 0 else .7, crack=2, dens=.85)
for i in range(N): came(m, B, [P(i, k, .006) for k in range(6)], r=.0085, seed=1000 + i)
for k, w, t in ((0, .034, .020), (1, .016, .016), (2, .016, .016), (3, .030, .020), (4, .014, .014), (5, .044, .028)): m.ring((0, pr[k][1], z0), (0, 1, 0), pr[k][0] + .004, B, w=w, t=t, lod=3 if k in (3, 5) else 2 if k == 0 else 1, sides=N, ref=(0, 0, 1), n=48, seed=1020 + k, opt=dict(engrave=.08) if k == 5 else None)
m.ring((0, pr[3][1] - .002, z0), (0, 1, 0), pr[3][0] + .012, B, w=.014, t=.016, mat='team', lod=3, sides=N, n=48, seed=1030); m.ring((0, .222, z0), (0, 1, 0), .474, B, w=.018, t=.014, mat='team', lod=3, sides=N, n=48, seed=1031)
for j, (a, b) in enumerate(((0, 3), (3, 5))): m.gem(slab([((0, pr[k][1], z0), pr[k][0], pr[k][0], 8, .5) for k in (a, b)], 1040 + j, jit=0), ('shadow', 'frost')[j], B, glow=1.); m.parts[-1].minlod = 2
m.gem(crystal(V(0, .30, z0), (0, 1, 0), .62, .088, sides=6, tip=.3, base_tip=.3, seed=1050), 'violet', B, bev=.004, glow=1.8, crack=6); m.gem(crystal(V(0, .24, z0), (0, 1, 0), .16, .06, sides=6, tip=.4, base_tip=.5, seed=1051), 'glowviolet', B, bev=.003, lod=1)
for i in range(6):                                          # small shards hung round the rim
    a = 2 * math.pi * (i + .5) / 6; p = V(math.sin(a) * .455, .20, z0 + math.cos(a) * .455); m.gem(crystal(p, (0, -1, 0), .11 + .03 * (i % 2), .020, sides=5, tip=.55, base_tip=.2, seed=1060 + i), ('violet', 'frost')[i % 2], B, bev=.002, lod=1, glow=1., crack=1)
c = m.at('Float.Motes')
for i in range(5):
    a = 2 * math.pi * i / 5; m.gem(crystal(V(math.cos(a) * .3, .0, z0 + math.sin(a) * .3), (0, 1, 0), .085, .022, sides=6, tip=.5, base_tip=.5, seed=1070 + i), 'cyan' if i % 2 else 'glowviolet', 'Float.Motes', bev=.002, lod=2)
W = 'Wrist.R'; G = V(-.592, 1.43, .092); d = unit(V(.265, 0, .964)); f = wframe(G, G + d, V(0, 1, 0))      # the clapper
shaft(m, W, f, d, -.26, .56, .021, ((-.12, -.05), (.05, .12)), collars=(-.22, .3, .5)); m.patch(lathe(f(0, 0), d, [(0, .52), (.042, .525), (.050, .55), (.078, .575), (.098, .62), (.104, .67), (.094, .72), (.066, .755), (.040, .765), (.034, .79), (0, .795)]), [(18, 16), (12, 10), (8, 5), (5, 3)], 'pewter', W, seed=1080, dens=1., opt=dict(engrave=.05))
for i in range(6):
    a = 2 * math.pi * i / 6; q = lambda r, y: f(math.cos(a) * r, y, math.sin(a) * r); m.gem(crystal(q(.075, .665), q(1, .665 + .25) - q(0, .665), .115, .025, sides=6, tip=.55, base_tip=0, seed=1090 + i), 'violet', W, bev=.002, lod=2, glow=1., crack=1); m.ring(q(.104, .672), q(1, .665) - q(0, .665), .026, W, w=.010, t=.008, sides=6, lod=0, n=12, seed=1097 + i)
fist(m, W, G, d, .021, V(-1, 0, 0), 'shadow', seed=1100)
if __name__ == '__main__': finish(m)
