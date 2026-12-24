"""Grubfolk Militia: farm hands under the Concord's debt. Straw hat with a green feather, brown shirt with rolled cuffs, hide
waistcoat, team neckerchief, armband and spear ribbon, canvas trousers, cuffed boots, plank buckler, spear, mint lantern."""
from folk import *
U = U2('Grubfolk Militia', 'concord/grubfolk-militia/grubfolk-militia.glb'); r = U.rig
M_ = Folk(U, 'm', dict(asian=.0, age=.62, muscle=.60, weight=.48, mods={'head/head-square': .4, 'nose/nose-hump-incr': .5, 'chin/chin-bones-incr': .3}), 'middleage_caucasian_male/middleage_lightskinned_male_diffuse.png', (.80, .70, .62))
SD = nz(np.array([.118, .583, .804])); SP, SH = np.array([-.22, 1.097, .19]), np.array([.16, 1.035, .225])
M_.grip('R', 'Weapon', SP, SD, 'Militia_Idle'); M_.grip('L', 'Shield', SH, [-1, 0, 0], 'Militia_Idle')
M_.head(stubble=.75); M_.hair(top=1.735); M_.beard(wide=.072)
for s in 'LR': M_.hand(s); M_.forearm(s); M_.sleeve(s, 'wool_brown', x1=.395, r1=.064, cuffmat='linen')
M_.shirt('wool_brown', low=.90, neck=1.505, arm=.172)
M_.ring('Skirt', (1.05, .80, 22), lambda a, t:   .022 + .030 * t * (np.cos(a) < 0) * np.abs(np.cos(a)) + .046 * t ** .8 + .010 * t * np.sin(9 * a + 2 * np.sin(2 * a)), 'wool_brown', lambda X: (lambda k, l: U.w(Hips=1 - k, **{'UpperLeg.L': k * l, 'UpperLeg.R': k * (1 - l)}))(smooth(-X[:, 1], -.97, -.76) * .75, smooth(X[:, 0], -.08, .08)), 620, sheet=True, amp=.012, fold=4, n=140, imp=1.3)
M_.trousers('canvas', y1=.375, rk=.094, r1=.062); M_.boots(r=.076, top=.405)
tw = M_.wt(M_.m.arm < .5)
# waistcoat: open front, shoulder straps from the shirt surface itself
V, F = M_.trunk; a = np.arctan2(V[:, 0], V[:, 2] - .035); y = V[:, 1]; open_ = .20 + .55 * smooth(y, 1.18, 1.46); hem = .955 - .03 * np.cos(a * 1); arm = 1 + (.215 - .092 * smooth(y, 1.21, 1.35) - np.abs(V[:, 0]))
keep = (np.abs(a) > open_) & (y > hem) & (arm > 1) & (y < 1.462); f = np.asarray(F); f = f[keep[f].all(1)]; us = np.unique(f); re = np.full(len(V), -1); re[us] = np.arange(len(us)); n = nz((V - [0, 1.2, .035]) * [1, .1, 1]); n[:, 1] += smooth(y, 1.38, 1.47) * .9; WV = (V + nz(n) * .011)[us]; WV, WF, _ = modded(WV, re[f], [('SMOOTH', dict(factor=.5, iterations=8))]); WV, WF = soften(WV, WF, 30); WV = cloth.puff(WV, .005, 14, 3)
U.add('Waistcoat', (WV, WF), 'hide', tw, 1300, sheet=True, th=.009, imp=1.4)

# belt, buckle, pouch
M_.ring('Belt', (1.045, .998, 5), lambda a, t: .024 + .020 * np.sin(np.pi * np.clip(t, .0, 1)) ** .35, 'leather', 'Hips', 260, mods=[('SOLIDIFY', dict(thickness=.006, offset=-1))], g3=('drop',))
zf = float(M_.m.trunkR(np.array([0.]), np.array([1.02]))[0]) + .035 + .046; buckle(U, 'Buckle', (0, 1.021, zf), rx(0), 'Hips', (.062, .054))
pc = loft([np.stack([np.sin(t_) * .052 * k, np.full(20, yy), np.cos(t_) * .028 * k + (.03 if yy > 0 else .034)], 1) for t_ in [np.linspace(0, 2 * np.pi, 20, endpoint=False)] for yy, k in ((-.065, .75), (-.055, 1.0), (0, 1.08), (.045, .95), (.06, .7))])
U.add('Pouch', tf(pc, ry(65), (.168, .945, .085)), 'leather', 'Hips', 150, dens=.9, g2=('Pouch', 'hull', 12), g3=('drop',))
# neckerchief: a rolled team band with the knot and two tails in front
t = np.linspace(0, 2 * np.pi, 60, endpoint=False); rows = []
for q in np.linspace(0, 2 * np.pi, 13)[:-1]: rows.append(np.stack([np.sin(t) * (.095 + .022 * np.cos(q)), 1.490 - .022 * np.cos(t) + .026 * np.sin(q) - .006 * np.cos(q), .030 + np.cos(t) * (.095 + .022 * np.cos(q))], 1))
V, F = grid(np.array(rows + rows[:1]), True); V = V + np.stack([fbm(np.stack([np.arctan2(V[:, 0], V[:, 2]) * 2, V[:, 1] * 60, V[:, 2] * 8], 1), 1, 3, k) for k in range(3)], 1) * .006; V, F = fix(V, F); U.add('Scarf', (V, F), 'team', 'Chest', 420, dens=1.1, imp=1.5, g3=('Scarf', 'hull', 14))
U.add('Knot', (lambda b: (cloth.puff(b[0], .004, 40), b[1]))(ball((.0, 1.452, .152), .021, 14, 10, (1.2, 1, .9))), 'team', 'Chest', 70, g3=('drop',))
for k, (dx, ln) in enumerate(((-.045, .150), (.035, .175))):
    p = bez([(dx * .1, 1.448, .148), (dx * .6, 1.405, .176), (dx * 1.0, 1.365, .182), (dx * 1.3, 1.448 - ln, .185)], 14); band(U, f'Tail{k}', p, np.interp(np.linspace(0, 1, 14), [0, .5, 1], [.012, .026, .030]), 'team', 'Torso', 120, up=lambda i, q: np.array([0, .2, 1.]), puff=.006, seed=k * 5, mods=[('SUBSURF', dict(levels=1))], imp=1.5, g3=('Scarf2', 'hull', 6))
# team armband over the left sleeve
G = M_.m.sleeve('L', None, x1=.395, x0=.150, r0=.090, r1=.064, grow=.12, cuff=False).f.G[4:-5]; x = G[..., 0].mean(0); j0, j1 = np.searchsorted(x, [.225, .300]); pr = G[:, j0:j1]; cc = pr.mean(0, keepdims=True); rad = np.linalg.norm(pr - cc, axis=2, keepdims=True); pr = cc + (pr - cc) * (np.maximum(rad, rad.mean()) + .007) / rad; V, F = grid(pr.transpose(1, 0, 2), True); V, F = axial(V, F); U.add('Armband', (V, F), 'team', M_.sw['L'], 260, sheet=True, th=.006, dens=1.1, imp=1.8)
# straw hat: braided rows sewn in a spiral
hc = np.array([0, 1.728, .052]); n = 72; a = np.linspace(0, 2 * np.pi, n, endpoint=False); s = np.linspace(0, 1, 150); cr = bez([(.002, .118, 0), (.045, .116, 0), (.078, .100, 0), (.094, .060, 0), (.099, .010, 0), (.115, -.004, 0), (.170, -.012, 0), (.225, -.020, 0), (.262, -.034, 0)], 150); T = nz(np.gradient(cr, axis=0)); N_ = np.stack([-T[:, 1], T[:, 0]], 1) * -1; L = np.r_[0, np.cumsum(np.linalg.norm(np.diff(cr, axis=0), axis=1))]; ridge = .0026 * np.abs(np.sin(np.pi * L / .0125)); rows = []; plain = []
for q, nn, rd, l in zip(cr, N_, ridge, L):
    rr = q[0] + nn[0] * -rd; wob = smooth(q[0], .10, .26); y = q[1] + rd + wob * (.016 * np.sin(2 * a + .6) + .007 * np.sin(5 * a + 1)) - .014 * wob * np.abs(np.sin(a)); e = .0010 * np.sin(a * 60 + (int(l / .0125) % 2) * np.pi) * (q[0] > .03); rows.append(np.stack([np.sin(a) * rr * (.93 if q[0] < .11 else .97), y + e, np.cos(a) * rr * 1.06], 1)); plain.append(rows[-1] - [0, 1, 0] * e[:, None] + [0, .0013 - rd, 0])
V, F = grid(np.array(rows), True); tilt = lambda V: (np.asarray(V) - hc) @ (rx(-5) @ rz(2)).T + hc; V, F = tilt(V + hc), F; f = F[20]; nn = np.cross(V[f[1]] - V[f[0]], V[f[2]] - V[f[0]]); F = F if nn[1] > 0 else [q[::-1] for q in F]
edge = np.array(rows[-1]); fr = V.copy(); fr[-n:] += nz((V[-n:] - hc) * [1, 0, 1]) * (.010 * np.abs(fbm(V[-n:], 90, 2, 8)))[:, None]
i_ = [0, 12, 24, 36, 48, 60, 70, 76, 82, 92, 104, 116, 128, 140, 149]; lv, lf = grid(np.array(plain)[i_][:, ::2], True); lv = tilt(lv + hc); g_ = lf[20]; lf = lf if np.cross(lv[g_[1]] - lv[g_[0]], lv[g_[2]] - lv[g_[0]])[1] > 0 else [q[::-1] for q in lf]; low, lf, _ = modded(lv, lf, [])
U.add('Hat', (fr, F), 'straw', 'Head', 1500, sheet=True, th=.010, dens=1.15, imp=2.2, low=(low, lf))
b = [np.stack([np.sin(a) * (.0985 + d) * .93, np.full(n, yy), np.cos(a) * (.0985 + d) * 1.06], 1) for yy, d in ((.050, -.004), (.046, .006), (.028, .008), (.008, .009), (.002, .000))]; V, F = grid(np.array(b) + hc, True); V, F = axial(V, F); U.add('HatBand', (tilt(V), F), 'leather_dark', 'Head', 180, mods=[('SUBSURF', dict(levels=1))], g3=('drop',))
props.plume(U, [tilt([(-.088, 1.752, .062)])[0], (-.112, 1.830, .035), (-.128, 1.905, -.010), (-.120, 1.965, -.070)], 'Head', mat='feather', n=1, w=.017, name='Feather', seed=3, spread=.5)
for p in U.parts[-2:]: p['imp'] = 1.6
# plank buckler: boards, iron rim and boss, team-painted cross band
SC = np.array([.16, 1.15, .275]); n = 60; a = np.linspace(0, 2 * np.pi, n, endpoint=False); R0 = .205; W_, bo = [], 7
for k in range(bo):
    x0, x1 = -R0 + 2 * R0 * k / bo + .0012, -R0 + 2 * R0 * (k + 1) / bo - .0012; xs = np.linspace(x0, x1, 7); h = np.sqrt(np.maximum(R0 ** 2 - xs ** 2, 1e-5)); dz = lambda x, y: .035 * (1 - (x * x + y * y) / R0 ** 2) + .0015 * np.sin(k * 2.3); ys = np.linspace(-1, 1, 15); fr = np.array([[(x, yy * hh, dz(x, yy * hh)) for x, hh in zip(xs, h)] for yy in ys]); bk = fr - [0, 0, .012]; V, F = grid(fr); V2, F2 = grid(bk); m = join((V, F), (V2, [q[::-1] for q in F2])); ring_ = [*range(0, 7), *[7 * i + 6 for i in range(1, 15)], *[14 * 7 + j for j in range(5, -1, -1)], *[7 * i for i in range(13, 0, -1)]]; o = len(V); m[1].extend([(ring_[i], ring_[i] + o, ring_[(i + 1) % len(ring_)] + o, ring_[(i + 1) % len(ring_)]) for i in range(len(ring_))]); W_.append(fix(*m))
for k, w_ in enumerate(W_): U.add(f'Plank{k}', tf(w_, None, SC), 'team' if k == 3 else 'wood', 'Shield', 110, dens=1.0, g2=('Board', 'hull', 60) if k != 3 else ('Mid', 'hull', 20), g3=('Board', 'hull', 24) if k != 3 else ('drop',), imp=1.2)
U.add('Rim', tf(ring((0, 0, .002), R0 + .001, .010, (0, 0, 1), 56, 8), None, SC), 'blackiron', 'Shield', 520, g2=('drop',), g3=('drop',))
U.add('Boss', tf(tf(lathe([(.080, 0), (.078, .006), (.060, .008), (.056, .022), (.042, .042), (.022, .054), (.0, .058)], 32), rx(90)), None, SC + [0, 0, .028]), 'iron', 'Shield', 260, mods=[('SUBSURF', dict(levels=1))], dens=1.1, g3=('Boss', 'hull', 10))
U.add('Studs', join(*[tf(ball((0, 0, 0), .0075, 8, 5), None, SC + [np.sin(q) * rr, np.cos(q) * rr, .038 * (1 - (rr / R0) ** 2) + .002]) for rr, m_ in ((.070, 6), (.175, 12)) for q in np.linspace(0, 2 * np.pi, m_, endpoint=False)]), 'iron', 'Shield', 260, g2=('drop',), g3=('drop',))
U.add('Handle', join(tube([(SH[0] - .085, SH[1], SH[2] + .036), (SH[0] - .055, SH[1], SH[2]), (SH[0] + .055, SH[1], SH[2]), (SH[0] + .085, SH[1], SH[2] + .036)], .013, 10), box((SC[0], SC[1] + .02, SC[2] - .018), (.03, .33, .014))), 'wood_dark', 'Shield', 130, g2=('drop',), g3=('drop',))
# spear: ash shaft, leather grip, lugged iron head, team ribbon
at = lambda m: tf(m, along(SD), SP + SD * .275); s = np.linspace(-.98, 1.38, 30)   # the old spear's slant and reach: the fight moves are made for them
s = np.linspace(-.98, 1.38, 30); U.add('Shaft', at(tube(np.stack([.004 * np.sin(s * 3.1), s, .003 * np.sin(s * 4.3 + 1)], 1), np.interp(s, [-.98, 1.38], [.0175, .0150]), 12)), 'wood', 'Weapon', 300, dens=.6, imp=1.5, g2=('shaft', 'prism', 5), g3=('shaft', 'prism', 4))
U.add('Grip', at(tube([(0, y, 0) for y in np.linspace(-.41, -.13, 26)], .0186 + .0012 * (np.arange(26) % 2), 12)), 'leather', 'Weapon', 180, dens=.8, g2=('drop',), g3=('drop',))
U.add('Butt', at(lathe([(.0, -1.06), (.006, -1.05), (.019, -.99), (.0195, -.94), (.018, -.94)], 12)), 'iron', 'Weapon', 50, g2=('drop',), g3=('drop',))
U.add('Socket', at(join(lathe([(.0155, 1.24), (.021, 1.245), (.0205, 1.33), (.024, 1.345), (.019, 1.36), (.013, 1.43)], 14), tube([(-.040, 1.375, 0), (0, 1.345, 0), (.040, 1.375, 0)], .0065, 8))), 'iron', 'Weapon', 180, g2=('drop',), g3=('drop',))
U.add('Head_', at(blade([(1.40, .012), (1.44, .030), (1.49, .043), (1.55, .041), (1.63, .028), (1.70, .013), (1.745, .001)], .010)), 'steel', 'Weapon', 90, mods=[('BEVEL', dict(width=.0015, segments=1))], imp=3, g3=('spearhead', 'hull', 8))
for k, (sx, ln) in enumerate(((-1, .30), (1, .24))): p = bez([(sx * .014, 1.225, 0), (sx * .05, 1.19, -.05), (sx * .055, 1.15, -.13), (sx * .085, 1.10, -ln)], 16); band(U, f'Ribbon{k}', at((p, []))[0], np.interp(np.linspace(0, 1, 16), [0, .3, 1], [.012, .028, .034]), 'team', 'Weapon', 130, up=lambda i, q: np.array([.9, .3, .3]), puff=.012, seed=k + 3, mods=[('SUBSURF', dict(levels=1))], imp=1.8)
U.add('Wrap', at(tube([(0, y, 0) for y in np.linspace(1.195, 1.245, 8)], .0215 + .002 * (np.arange(8) % 2), 12)), 'team', 'Weapon', 90, g2=('drop',), g3=('drop',))
# mint lantern on the right hip, and a debt note pinned to the waistcoat
props.lantern(U, (-.212, .955, .075), 'Hips', s=.92, glow='mint'); mend(U, 'Lantern'); U.add('LanternHook', tube([(-.180, 1.02, .070), (-.206, 1.015, .074), (-.212, .985, .075)], .005, 6), 'blackiron', 'Hips', 30, g2=('drop',), g3=('drop',))
props.tag(U, (-.098, 1.30, .190), rx(-12) @ ry(-24), 'Torso', size=(.062, .092))
if __name__ == '__main__': U.build(sys.argv[1] if len(sys.argv) > 1 else '/tmp/cc/out/grubfolk-militia')
