from body import *
m = Model('the-maestro', OLD + 'the-maestro/the-maestro.glb'); m.budget = (24000, 9000, 2400, 500)
torso(m, .19, .125, seed=23, heart='glowviolet', tassets=4, tl=.15, druse=False); arms(m, (.049, .043), ('shadow', 'frost'), seed=180, pauldron=.95); legs(m, (.066, .053), seed=280); yoke(m); head(m, 'kite', 1.4, 'frost', 311, light='glowviolet')
z0 = .045; n0 = len(m.parts)
for j in range(4):                                          # the tailcoat: two trains of long violet shards
    x = .040 + .046 * j; L = .66 - .085 * j; u = -unit(V(.11 * j, -1, -.30)); top = V(x, 1.03, -.05 - .004 * j + .012 * j); n = V(.15 * j, .2, -1)
    m.gem(plate(top - u * L * .5, u, n, L, .082, .026, seed=900 + j, top=.6, bot=.22), 'violet', 'Hips', bev=.004, lod=3 if j < 3 else 2, glow=1.2 if j in (0, 2) else .8, crack=3, dens=1.1)
    m.gem(plate(top - u * .10 + n * .016, u, n, .20, .062, .020, seed=910 + j, top=.7, bot=.3), 'frost' if j % 2 else 'violet', 'Hips', bev=.003, lod=1, glow=.7); came(m, 'Hips', [top + n * .012, top - u * .16 + n * .022], r=.004, seed=915 + j)
P = [V(.022, 1.455, .172), V(.128, 1.470, .135), V(.165, 1.40, .135), V(.030, 1.10, .150), V(.105, 1.25, .185), V(.024, 1.24, .218)]    # lapels
m.gem(hull(P + [p - V(0, 0, .045) for p in P], 920, axis=V(.2, 1, 0)), 'violet', 'Chest', bev=.003, lod=2, glow=.9); came(m, 'Chest', [P[1], P[2], P[4], P[3]], r=.0045, seed=921)
for i, a in enumerate((-.35, 0, .35)): m.gem(plate(V(.10 + .02 * i, 1.545 - .012 * i, .02 - a * .16), V(.35, 1, a * -.3), V(1, .1, -a), .14 - .02 * i, .060, .020, seed=925 + i), 'violet', 'Chest', bev=.003, lod=1, glow=.7)     # raised collar
m.mirror(n0)
S = [V(.150, 1.475, .125), V(.095, 1.39, .205), V(.035, 1.27, .222), V(-.045, 1.17, .186), V(-.12, 1.07, .125), V(-.135, 1.02, .08)]    # sash of enamel scales
m.bar(S, .034, 'Chest', ry=.0065, mat='team', ref=(0, 0, 1), p=.4, segs=((22, 8), (12, 6), (6, 4), (3, 3)), seed=930, dens=1.) if 0 else None
for i in range(9):
    t = i / 8 * (len(S) - 1); k = min(int(t), len(S) - 2); p = S[k] + (S[k + 1] - S[k]) * (t - k); u = unit(S[k] - S[k + 1]); n = unit(V(p[0] * 1.2, .05, 1)); m.gem(plate(p + n * .006, u, n, .062, .056, .010, seed=940 + i, top=.8, bot=.6), 'team', 'Chest', bev=.002, lod=3 if i % 2 == 0 else 2)
# the crown of seven tuning forks
B = 'Float.Crown'; c = V(0, 2.04, z0); R = .152; T = len(m.parts)
m.ring(c, (0, 1, 0), R, B, w=.022, t=.012, lod=3, n=42, sides=14, seed=950, opt=dict(engrave=.05)); m.ring(c - V(0, .016, 0), (0, 1, 0), R, B, w=.007, t=.016, lod=0, n=42, sides=14, seed=951)
f0 = lambda a, b, w=0.: c + V(R + b * .2 + w, b, a); k0 = len(m.parts)
m.bar([f0(-.021, .105)] + [f0(math.cos(t) * .021, .038 + math.sin(t) * .021) for t in np.linspace(math.pi, 2 * math.pi, 7)] + [f0(.021, .105)], .0068, B, segs=((18, 6), (8, 5), (4, 3)), mat='silver', seed=955)
m.bar([f0(0, -.01), f0(0, .02)], .0085, B, segs=((3, 6), (1, 4)), mat='silver', seed=956); m.gem(crystal(f0(0, .035), (.2, 1, 0), .065, .011, sides=5, tip=.5, base_tip=.3, seed=957), 'cyan', B, bev=.001, lod=2)
a = math.pi / 7; Q = rot_about(c, (0, 1, 0), a); p = c + (Q[:3, :3] @ V(R, -.055, 0)); m.gem(crystal(p, (0, 1, 0), .085, .015, sides=6, tip=.4, base_tip=.45, seed=958), 'violet', B, bev=.002, lod=2, glow=1.2, crack=1)
base = m.parts[k0:]
for i in range(1, 7):
    for g in base: m.copy(g, B, M=rot_about(c, (0, 1, 0), 2 * math.pi * i / 7))
m.gem(crystal(V(0, 1.995, z0), (0, 1, 0), .165, .040, sides=6, tip=.4, base_tip=.4, seed=960), 'team', B, bev=.003, dens=1.2); m.ring((0, 2.075, z0), (0, 1, 0), .046, B, w=.010, t=.008, sides=6, lod=1, seed=961)
for i in range(3): a = i * 2 * math.pi / 3; came(m, B, [c + V(math.cos(a) * R, 0, math.sin(a) * R), V(math.cos(a) * .045, 2.07, z0 + math.sin(a) * .045)], r=.0045, seed=963 + i)
W = 'Wrist.R'; G = V(-.592, 1.43, .088); d = unit(V(.295, 0, .955)); f = wframe(G, G + d, V(0, 1, 0))       # the baton
m.gem(crystal(f(0, -.10), d, .66, .0165, sides=6, tip=.30, base_tip=.08, seed=970), 'clear', W, bev=.002, glow=1.6, crack=3, dens=1.1); m.gem(crystal(f(0, .50), d, .12, .012, sides=5, tip=.6, base_tip=.5, seed=971), 'cyan', W, bev=.001, lod=2)
for y in (-.045, .05, .30): m.ring(f(0, y), d, .0195, W, w=.012, t=.008, mat='silver', lod=1, n=14, seed=975 + int(y * 100))
q = np.linspace(0, 5 * math.pi, 36); m.bar([f(math.cos(a) * .0205, .06 + a / q[-1] * .22, math.sin(a) * .0205) for a in q], .003, W, segs=((56, 5), (22, 3)), mat='silver', seed=978, dens=.6); m.gem(crystal(f(0, -.09), -d, .055, .020, sides=6, tip=.5, base_tip=.4, seed=979), 'violet', W, bev=.002, lod=1, glow=1.)
fist(m, W, G, d, .0155, V(-1, 0, 0), 'shadow', seed=980)
if __name__ == '__main__': finish(m)
