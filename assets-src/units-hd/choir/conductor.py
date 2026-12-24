from body import *
m = Model('conductor', OLD + 'conductor/conductor.glb')
torso(m, .20, .13, seed=19, tassets=0); arms(m, (.051, .046), seed=160, left_hand=False); legs(m, (.068, .054), seed=260); yoke(m); head(m, 'kite', 1.5, 'frost', 307); team_shard(m)
z0 = .045
for i in range(14):                                         # the robe: long hanging shards, two deep, open over the legs front and back
    a = 2 * math.pi * (i + .5) / 14; sx, cz = math.sin(a), math.cos(a); L = (.44, .57)[i % 2]; n = V(sx * .75, .16, cz); u = -V(sx * .20, -1, cz * .13)
    top = V(sx * .195, .945, z0 + cz * .148) ; c = top - u / np.linalg.norm(u) * L * .5
    m.gem(plate(c, u, n, L, .098, .030, seed=700 + i, top=.55, bot=.22), ('shadow', 'frost', 'frost')[i % 3], 'Hips', bev=.004, lod=3, glow=1. if i % 5 == 0 else .7, crack=2)
    m.gem(plate(top + V(sx * .026, -.055, cz * .026), u, n, .15, .060, .024, seed=720 + i, top=.7, bot=.3), ('frost', 'violet')[i % 2], 'Hips', bev=.003, lod=1, glow=.7)
    m.bar([top + V(sx * .012, .012, cz * .012), top + V(sx * .034, -.02, cz * .034)], .0045, 'Hips', segs=((3, 6), (1, 4)), seed=740 + i, dens=.5)
m.ring((0, .950, z0), (0, 1, 0), .207, 'Hips', w=.030, t=.016, ry=.160, mat='team', lod=3, seed=750, n=40, sides=14); m.ring((0, .928, z0), (0, 1, 0), .212, 'Hips', w=.009, t=.016, ry=.165, lod=1, seed=751, n=40, sides=14)
c = m.at('Float.Aura')                                      # the ring of notes that circles its waist
for i in range(6):
    a = 2 * math.pi * i / 6; p = c + V(math.cos(a) * .42, math.sin(2 * a) * .03, math.sin(a) * .42)
    m.gem(crystal(p - V(0, .07, 0), (math.cos(a) * .15, 1, math.sin(a) * .15), .145, .024, sides=6, tip=.4, base_tip=.4, seed=760 + i), ('frost', 'violet')[i % 2], 'Float.Aura', bev=.002, lod=3 if i % 2 == 0 else 2, glow=1.2, crack=2); m.ring(p, (math.cos(a) * .15, 1, math.sin(a) * .15), .030, 'Float.Aura', w=.007, t=.006, sides=6, lod=1, seed=770 + i, dens=.6)
W = 'Wrist.L'; d = unit(V(-1.15, .17, -.06)); G = V(.592, 1.443, .086); f = wframe(G, G + d, V(0, 1, 0))
shaft(m, W, f, d, -1.03, 1.00, .0165, ((-.13, -.05), (.05, .15)), collars=(-.70, -.35, .45, .75, .96), mat='pewter')
fork_prongs(m, W, f, .97, .42, .102, r=.015, base=.085, seed=800, dens=1.); fork_prongs(m, W, lambda a, b, c=0.: f(c, b, a), .98, .22, .062, r=.009, base=.06, seed=801, lod=1)
m.gem(crystal(f(0, 1.10), d, .30, .054, sides=6, tip=.36, base_tip=.36, seed=810, ref=V(0, 1, 0)), 'frost', W, bev=.004, glow=1.6, crack=6, dens=1.2); m.ring(f(0, 1.25), d, .062, W, w=.012, t=.009, sides=6, lod=1, seed=811)
for a in (-1, 1): m.gem(crystal(f(a * .102, 1.37), d, .10, .016, sides=5, tip=.6, base_tip=.1, seed=813 + a), 'cyan', W, bev=.002, lod=1)
m.gem(crystal(f(0, -1.01), -d, .10, .024, sides=5, tip=.6, base_tip=.2, seed=820), 'shadow', W, bev=.003, lod=2, glow=.7)
q = np.linspace(0, 8 * math.pi, 50); m.bar([f(math.cos(a) * .020, .5 + a / q[-1] * .22, math.sin(a) * .020) for a in q], .0032, W, segs=((70, 5), (28, 3)), mat='silver', seed=825, dens=.5)
fist(m, W, G, d, .0175, V(0, 0, 1), 'shadow', seed=830); fist(m, 'Wrist.R', m.at('Wrist.R') + V(-.062, -.004, .004), V(0, .1, 1), .011, V(-1, 0, 0), 'shadow', 860)
if __name__ == '__main__': finish(m)
