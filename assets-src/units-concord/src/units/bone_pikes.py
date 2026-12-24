"""Bone Pikes: skeleton pikemen owned by the Concord. Green-bronze morion with a red plume, gorget, torn team cape, sash
and waist rags, a debt note with a wax seal, ghost light in the eyes, long pike with a team pennon."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from build import *; from geo import *; import skeleton as S, props, cloth
U = Unit('Bone Pikes', 'concord/bone-pikes/bone-pikes.glb'); r = U.rig
p, d = np.array([-.05, 1.15, .25]), nz([.1, .55, .82]); hold = {s: S.grip(r, s, 'Weapon', p, d, 'Pikes_Idle') for s in 'LR'}
bones = S.pieces(r, hold)
for q in bones:
    V, F, low = q['V'], q['F'], None
    if q['name'] == 'Skull': low = solid(V, F); V, F, _ = decimate(V, F, 60000)
    U.add(q['name'], (V, F), 'teeth' if 'Teeth' in q['name'] else 'bone', q['bone'], q['tri'], g2=q['g2'], g3=q['g3'], dens=1.35 if q['bone'] == 'Head' else 1.0, imp=1.5 if q['name'] == 'Skull' else 1, low=low)
W = lambda **k: U.w(**k)
for s in (-1, 1): U.add(f'Eye{s}', ball((s * .0385, 1.677, .118), .0155, 10, 7), 'mint', 'Head', 40, dens=.5, imp=2, g3=(f'eye{s}', 'hull', 6))
# ---- morion: brim that dips at the sides and sweeps up to a point front and back, tall comb, brass rivets and edge
n = 56; a = np.linspace(0, 2 * np.pi, n, endpoint=False); hc = np.array([0, 1.735, .062]); rings = []
for rr, y in ((.001, .148), (.035, .143), (.066, .126), (.092, .096), (.107, .058), (.112, .022), (.1125, .004), (.119, -.004)): rings.append(np.stack([np.sin(a) * rr * .93, np.full(n, y), np.cos(a) * rr * 1.14], 1))
for t in np.linspace(.25, 1, 7):
    fr = np.abs(np.cos(a)); w_ = .118 + t * (.050 + .058 * fr ** 6); y = -.006 - .030 * t * (1 - fr ** 2) + .066 * t ** 1.6 * fr ** 5; rings.append(np.stack([np.sin(a) * w_ * .93, y, np.cos(a) * w_ * 1.14], 1))
MV, MF = grid(np.array(rings) + hc, True); MV, MF = fix(MV, MF); tilt = lambda V: (V - hc) @ rx(-4).T + hc
U.add('Morion', (tilt(MV), MF), 'verdigris', 'Head', 1500, mods=[('SOLIDIFY', dict(thickness=.005, offset=-1)), ('SUBSURF', dict(levels=1))], dens=1.5, imp=1.6, g3=('helm', 'hull', 34))
e = rings[-1] + hc; U.add('MorionEdge', (lambda m: (tilt(m[0]), m[1]))(tube(np.vstack([e, e[:1]]), .0055, 7, (False, False))), 'brass', 'Head', 420, dens=.8, g2=('drop',), g3=('drop',))
c = bez([(0, -.004, .150), (0, .095, .128), (0, .180, .055), (0, .196, -.010), (0, .150, -.085), (0, .010, -.150)], 26); ri = []
for q, w_ in zip(c, np.interp(np.linspace(0, 1, 26), [0, .15, .5, .85, 1], [.004, .012, .015, .012, .004])): o = nz(q * [0, 1, 1]) * .5; b = q - nz(q) * .055; ri.append(np.array([b + [w_ * 1.5, 0, 0], q * .985 + [w_, 0, 0], q + nz(q) * .006, q * .985 - [w_, 0, 0], b - [w_ * 1.5, 0, 0]]))
CV, CF = grid(np.array(ri)); CV = tilt(CV + hc); f0 = CF[0]; CF = CF if np.cross(CV[f0[1]] - CV[f0[0]], CV[f0[2]] - CV[f0[0]])[0] > 0 else [f[::-1] for f in CF]
U.add('Comb', (CV, CF), 'verdigris', 'Head', 260, mods=[('SUBSURF', dict(levels=1))], dens=1.3, imp=1.3, g3=('helm', 'hull', 34))
U.add('Rivets', join(*[tf(ball((0, 0, 0), .0062, 8, 6), None, tilt(np.array([[np.sin(t) * .1155 * .93, .016, np.cos(t) * .1155 * 1.14]]) + hc)[0]) for t in np.linspace(0, 2 * np.pi, 18, endpoint=False)]), 'brass', 'Head', 360, dens=.8, g2=('drop',), g3=('drop',))
props.plume(U, [(.0, 1.80, -.075), (.0, 1.905, -.125), (.0, 1.965, -.225), (.0, 1.925, -.335), (.0, 1.80, -.40)], 'Head', n=4, w=.055)
U.add('PlumeCup', tf(lathe([(.010, 0), (.016, .02), (.014, .05), (.020, .075)], 12), rx(-40), (0, 1.765, -.062)), 'brass', 'Head', 90, g2=('drop',), g3=('drop',), mods=[('SOLIDIFY', dict(thickness=.003))])
# chin strap
U.add('Strap', tube(bez([(.106, 1.735, .07), (.092, 1.66, .10), (.05, 1.572, .135), (0, 1.553, .146), (-.05, 1.572, .135), (-.092, 1.66, .10), (-.106, 1.735, .07)], 24), .006, 6, flat=.35), 'leather', 'Head', 130, g2=('drop',), g3=('drop',))
# ---- gorget plate round the neck
g = []
for y, rx_, rz_, dz in ((1.555, .070, .072, .034), (1.52, .080, .080, .034), (1.488, .112, .102, .036), (1.462, .150, .128, .040), (1.436, .170, .146, .044)): g.append(np.stack([np.sin(a) * rx_, y - .034 * np.maximum(np.cos(a), 0) ** 2 * (1.555 - y) / .12, np.cos(a) * rz_ + dz], 1))
GV, GF = fix(*grid(np.array(g), True)); U.add('Gorget', (GV, GF), 'verdigris', 'Chest', 520, mods=[('SOLIDIFY', dict(thickness=.005, offset=-1)), ('SUBSURF', dict(levels=1))], dens=1.2, g3=('gorget', 'hull', 16))
U.add('GorgetEdge', tube(np.vstack([g[-1], g[-1][:1]]), .0055, 7, (False, False)), 'brass', 'Chest', 260, dens=.8, g2=('drop',), g3=('drop',))
# ---- cloth, hung over the real bones
near = [q for q in bones if q['bone'] in ('Torso', 'Chest', 'Hips', 'Shoulder.L', 'Shoulder.R', 'Abdomen', 'UpperLeg.L', 'UpperLeg.R')]
cols = [decimate(np.asarray(q['V']), q['F'], 260)[:2] for q in near if len(q['F']) > 900] + [(GV, GF)]
torso_w = lambda V: (lambda t, h: U.w(Chest=t, Torso=(1 - t) * (1 - h), Hips=h))(smooth(V[:, 1], 1.30, 1.42), smooth(-V[:, 1], -1.12, -.98))
# cape: gathered at the collar, down the back and over both shoulders
nx, ny = 64, 46; th = np.linspace(-2.25, 2.25, nx); P = np.array([[(np.sin(t) * (.115 + .20 * v ** .8 + .02 * np.sin(t * 9) * v), 1.492 - .50 * v * (1 - .22 * abs(np.sin(t))) + .012 * np.sin(t * 13) * v, .030 - np.cos(t) * (.095 + .16 * v ** .8 + .022 * np.sin(t * 9 + 1) * v)) for t in th] for v in np.linspace(0, 1, ny)]); V, F = grid(P); F = [f[::-1] for f in F]
pin = (np.repeat(np.arange(ny), nx) == 0).astype(float); V = cloth.drape(V, F, pin, cols, 40); V, F, tv, u_ = cloth.refine(V, ny, nx, 3); V, F, ix = cloth.tear(V, F, tv, 3, .34, 13, .02, u_)
def outward(V, F, c=(0, 1.2, .04)):
    C = np.array([V[list(f)].mean(0) - c for f in F]); N = np.array([np.cross(V[f[1]] - V[f[0]], V[f[2]] - V[f[0]]) for f in F]); C[:, 1] = 0; return F if (C * N).sum() > 0 else [f[::-1] for f in F]
F = outward(V, F); U.add('Cape', (V, F), 'team', torso_w, 1700, sheet=True, th=.007, dens=1.1, imp=1.6)
# waist rags: two torn layers hung from a rope belt
def rag_w(V):
    dn = smooth(-V[:, 1], -.97, -.66) * .85; l = smooth(V[:, 0], -.07, .07); return U.w(Hips=1 - dn, **{'UpperLeg.L': dn * l, 'UpperLeg.R': dn * (1 - l)})
for k, (mat, ln, sd, rr, fr) in enumerate((('wool_grey', .50, 5, 0, 9), ('team', .40, 8, .012, 7))):
    nx, ny = 84, 34; th = np.linspace(0, 2 * np.pi, nx, endpoint=False); P = np.array([[(np.sin(t) * (.150 + rr + .085 * v + .014 * np.sin(t * 15 + k) * v), 1.045 - ln * v, .030 + np.cos(t) * (.108 + rr + .085 * v + .014 * np.cos(t * 15) * v)) for t in th] for v in np.linspace(0, 1, ny)]); V, F = grid(P, True); pin = (np.repeat(np.arange(ny), nx) == 0).astype(float)
    V = cloth.drape(V, F, pin, cols, 34, gap=.006 + rr * .6); V, F, tv, u_ = cloth.refine(V, ny, nx, 3, True); V, F, ix = cloth.tear(V, F, tv, sd, .72, fr, .06, u_); F = outward(V, F); U.add(f'Rags{k}', (V, F), mat, rag_w, 1000, sheet=True, th=.006, imp=1.4 if k else 1)
t = np.linspace(0, 2 * np.pi, 60); core = np.stack([np.sin(t) * .166, 1.040 + .006 * np.sin(3 * t), .030 + np.cos(t) * .124], 1)
rope = [tube(core + .0085 * (np.cos(t * 26 + q)[:, None] * nz(core * [1, 0, 1]) + np.sin(t * 26 + q)[:, None] * [0, 1, 0]), .0075, 6, (False, False)) for q in (0, 2.1, 4.2)]
U.add('Rope', join(*rope), 'leather', 'Hips', 420, dens=.8, g2=('rope', 'hull', 24), g3=('drop',))
U.add('RopeEnd', join(tube(bez([(.03, 1.04, .160), (.045, .98, .185), (.04, .90, .205), (.05, .83, .20)], 12), .010, 7), ball((.03, 1.035, .160), .019, 10, 8)), 'leather', rag_w, 90, g2=('drop',), g3=('drop',))
# sash from the left shoulder to the right hip, on the ribs
t = np.linspace(0, 1, 40); mid = bez([(.095, 1.475, -.055), (.118, 1.500, .035), (.085, 1.435, .155), (.0, 1.30, .195), (-.085, 1.17, .180), (-.160, 1.075, .085), (-.150, 1.06, -.02)], 40); T = np.gradient(mid, axis=0); out_ = nz(np.stack([mid[:, 0], np.interp(t, [0, .2, .4, 1], [1.5, 1.2, .1, 0]) * .1, mid[:, 2] - .035], 1)); X = nz(np.cross(T, out_)); P = np.array([[m + x * e * .052 + o * (.010 * np.sin(e * 5 + i * .28) + .006) for e in np.linspace(-1, 1, 9)] for i, (m, x, o) in enumerate(zip(mid, X, out_))]); V, F = grid(P); f0 = F[len(F) // 2]; nn = np.cross(V[f0[1]] - V[f0[0]], V[f0[2]] - V[f0[0]]); F = F if nn[2] > 0 else [f[::-1] for f in F]
U.add('Sash', (cloth.puff(V, .004, 25, 2), F), 'team', torso_w, 260, mods=[('SUBSURF', dict(levels=2))], sheet=True, th=.006, dens=1.2, imp=1.5)
props.tag(U, (.085, 1.375, .188), rx(-14) @ ry(16), 'Torso')
# ---- pike
R = frame(d, (0, 0, 1)); at = lambda m: tf(m, R, p); s = np.linspace(-1.1, 2.98, 34); wob = np.stack([.004 * np.sin(s * 2.1), s, .003 * np.sin(s * 3.3 + 1)], 1)
U.add('Shaft', at(tube(wob, np.interp(s, [-1.1, 2.98], [.0185, .0155]), 12)), 'wood', 'Weapon', 420, dens=.55, imp=1.4, g2=('shaft', 'prism', 5), g3=('shaft', 'prism', 4))
U.add('Butt', at(lathe([(.0, -1.17), (.008, -1.15), (.021, -1.08), (.022, -1.02), (.0195, -1.02)], 12)), 'iron', 'Weapon', 60, g2=('drop',), g3=('drop',))
U.add('Grip', at(tube([(0, y, 0) for y in np.linspace(-.13, .42, 30)], .0195 + .0012 * (np.arange(30) % 2), 12)), 'leather', 'Weapon', 220, dens=.8, g2=('drop',), g3=('drop',))
U.add('PikeHead', at(blade([(2.99, .013), (3.03, .020), (3.08, .034), (3.14, .041), (3.22, .036), (3.34, .021), (3.45, .002)], .011)), 'steel', 'Weapon', 90, mods=[('BEVEL', dict(width=.0015, segments=1))], imp=3, g3=('head', 'hull', 8))
U.add('Socket', at(join(lathe([(.0168, 2.80), (.0215, 2.81), (.021, 2.90), (.025, 2.915), (.021, 2.93), (.017, 3.0), (.010, 3.03)], 14), *[box((sx * .0205, 2.62, 0), (.006, .46, .013)) for sx in (-1, 1)], *[tf(ball((0, 0, 0), .0055, 8, 5), None, (sx * .0245, y, 0)) for sx in (-1, 1) for y in (2.46, 2.62, 2.77)])), 'iron', 'Weapon', 260, dens=1.0, g2=('drop',), g3=('drop',))
nx, ny = 40, 16; P = np.array([[(.020 + .50 * v, 2.60 + (e * .115) * (1 - .30 * v) - .055 * v ** 2, .030 * np.sin(v * 8 + e * .7) * v ** .6) for e in np.linspace(-1, 1, ny)] for v in np.linspace(0, 1, nx)]); V, F = grid(P); vv, ee = np.repeat(np.linspace(0, 1, nx), ny), np.tile(np.linspace(-1, 1, ny), nx); F = [f for f in F if vv[list(f)].mean() < .60 + .40 * abs(ee[list(f)].mean()) + .05 * np.sin(ee[list(f)].mean() * 17)]
used = sorted({i for f in F for i in f}); mp = {i: k for k, i in enumerate(used)}; U.add('Pennon', at((cloth.puff(V[used], .006, 14, 4), [tuple(mp[i] for i in f) for f in F])), 'team', 'Weapon', 420, mods=[('SUBSURF', dict(levels=1))], sheet=True, th=.006, imp=2)
if __name__ == '__main__': U.build(sys.argv[1] if len(sys.argv) > 1 else '/tmp/cc/out/bone-pikes')
