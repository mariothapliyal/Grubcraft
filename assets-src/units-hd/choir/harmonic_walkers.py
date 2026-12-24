from body import *
m = Model('harmonic-walkers', OLD + 'harmonic-walkers/harmonic-walkers.glb')
torso(m, .27, .17, seed=17, mats=('deep', 'shadow'), tl=.21, hl=1.25); arms(m, (.078, .070), ('deep', 'frost'), seed=150, pauldron=1.32, shard=.20); legs(m, (.098, .082), ('deep', 'frost'), seed=250, knee=1.3, foot=1.25); yoke(m, gap=.058); head(m, 'quartz', 1.3, 'shadow', 305); team_shard(m)
n0 = len(m.parts); S = V(.19, 1.47, .055); rng = np.random.default_rng(4)
for i in range(6):                                          # druses bursting from the shoulders
    m.gem(crystal(S + V(rng.uniform(-.05, .05), .015, rng.uniform(-.06, .06)), V(rng.uniform(.0, .9), 1, rng.uniform(-.55, .45)), (.27, .23, .2, .17, .14, .12)[i], rng.uniform(.028, .040), sides=6, tip=.34, base_tip=0, seed=600 + i), ('frost', 'shadow', 'deep')[i % 3], 'Shoulder.L', bev=.004, lod=2 if i < 3 else 1, glow=1. if i == 0 else .8)
H = m.at('UpperLeg.L'); m.gem(plate(H + V(.035, -.13, .085), V(-.12, 1, .1), V(.35, 0, 1), .30, .17, .045, seed=610), 'shadow', 'UpperLeg.L', bev=.005, lod=2, glow=.9)
m.mirror(n0)
W = 'Wrist.R'; G = V(-.615, 1.43, .075); d = unit(V(.26, 0, .965)); f = wframe(G, G + d, V(0, 1, 0))
shaft(m, W, f, d, -.28, .10, .021, ((-.23, -.05), (.052, .085)), collars=(-.26,)); m.gem(crystal(f(0, -.265), -d, .10, .030, sides=6, tip=.5, base_tip=.2, seed=620), 'shadow', W, bev=.003, lod=2, glow=.8)
fork_prongs(m, W, f, .08, .24, .100, r=.024, base=.075, seed=630, dens=1.); m.ring(f(0, .098), d, .036, W, w=.05, t=.016, sides=6, lod=2, seed=631)
for a in (-1, 1):                                           # two great prongs of edged glass
    m.gem(hull([f(a * .072, .16, c * .016) for c in (-1, 1)] + [f(a * .118, .15, c * .018) for c in (-1, 1)] + [f(a * .066, .70, 0), f(a * .148, .30, 0), f(a * .146, .80, 0), f(a * .098, 1.16, 0), f(a * .10, .34, .027), f(a * .10, .34, -.027), f(a * .105, .82, .022), f(a * .105, .82, -.022), f(a * .060, .30, 0)], 640 + a, axis=d), 'frost', W, bev=.004, glow=1.3, crack=6, dens=1.15)
    for i, y in enumerate((.20, .29)): m.ring(f(a * .104, y), d, .049, W, w=.018, t=.010, ry=.030, ref=V(0, 1, 0), lod=1 if i else 2, seed=645 + i + a, sides=6)
m.gem(crystal(f(0, .15), d, .46, .036, sides=6, tip=.45, base_tip=.35, seed=650), 'violet', W, bev=.003, glow=1.6, crack=5); m.gem(crystal(f(0, .24), d, .20, .014, sides=4, tip=.5, base_tip=.5, seed=651), 'glowviolet', W, lod=0)
fist(m, W, G, d, .021, V(-1, 0, 0), 'deep', seed=480, s=1.25)
if __name__ == '__main__': finish(m)
