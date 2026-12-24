from body import *
m = Model('tuner', OLD + 'tuner/tuner.glb')
torso(m, .17, .115, seed=7, tassets=4, tl=.15); arms(m, (.049, .044), seed=140, pauldron=.82, shards=False); legs(m, (.068, .054), seed=240); yoke(m); head(m, 'quartz', .9, 'frost', 303, wings=False); team_shard(m)
W = 'Wrist.R'; G = V(-.59, 1.43, .09); d = unit(V(.36, 0, .93)); f = wframe(G, G + d, V(1, 0, 0))
shaft(m, W, f, d, -.13, .42, .018, ((-.105, -.045), (.045, .105)), collars=(.20, .36)); fork_prongs(m, W, f, .40, .20, .058, r=.0145, base=.055, seed=450, dens=1.)
m.gem(crystal(f(0, .455), d, .17, .024, sides=6, tip=.42, base_tip=.4, seed=460), 'cyan', W, bev=.002, lod=2); m.ring(f(0, .455), d, .020, W, w=.016, t=.008, lod=1, seed=461)
for a in (-1, 1): m.gem(crystal(f(a * .058, .565), d, .10, .014, sides=5, tip=.5, base_tip=.1, seed=463 + a), 'frost', W, bev=.002, lod=1, glow=1.)
fist(m, W, G, d, .018, V(-1, 0, 0), 'shadow', seed=480)
# the resonator it strikes: a great crystal in a pewter cradle, floating at its shoulder
B = 'Float.Resonator'; c = m.at(B)
m.gem(crystal(c - V(0, .21, 0), (0, 1, 0), .44, .062, sides=6, tip=.30, base_tip=.30, seed=501), 'deep', B, bev=.004, glow=1.3, crack=6, dens=1.2)
for i, y in enumerate((-.085, .085)): m.ring(c + V(0, y, 0), (0, 1, 0), .072, B, w=.022, t=.012, sides=6, lod=2, seed=510 + i, n=36)
for i in range(6):
    a = i * math.pi / 3 + (.5 * math.pi / 3 if 0 else 0); q = V(math.cos(a) * .078, 0, math.sin(a) * .078); came(m, B, [c + q + V(0, -.085, 0), c + q + V(0, .085, 0)], r=.005, seed=515 + i)
for i in range(4): m.gem(crystal(c + V(math.cos(i * 1.6) * .045, -.12 + .06 * i, math.sin(i * 1.6) * .045), V(math.cos(i * 1.6), 1.1, math.sin(i * 1.6)), .12, .016, sides=5, tip=.45, base_tip=0, seed=530 + i), ('frost', 'shadow')[i % 2], B, bev=.002, lod=2 if i < 2 else 1, glow=.9)
m.gem(crystal(c + V(0, -.02, .052), (0, 0, 1), .045, .022, sides=6, tip=.55, base_tip=0, seed=540), 'cyan', B, bev=.002, lod=1); rose(m, B, c + V(0, -.02, .074), V(0, 0, 1), .032, seed=541, petals=6)
# tool loop on the belt: three small tuning rods
for i in range(3): m.bar([V(-.115 - .012 * i, .97, .075 - .03 * i), V(-.128 - .012 * i, .87 - .015 * i, .080 - .03 * i)], .006, 'Hips', segs=((4, 6), (1, 4)), mat='silver', seed=550 + i)
if __name__ == '__main__': finish(m)
