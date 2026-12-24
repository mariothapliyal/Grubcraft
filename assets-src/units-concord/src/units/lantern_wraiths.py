"""Lantern Wraiths: hooded ghosts of lamplighters. A torn robe that thins into a ragged glowing tail instead of legs, a deep hood with
a skull and two mint eyes, bone hands, a torn team-colour mantle and sash, and a crook staff with a mint lantern. They hover."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from build import *; from geo import *; import skeleton as S, props, cloth
U = Unit('Lantern Wraiths', 'concord/lantern-wraiths/lantern-wraiths.glb'); r = U.rig; clip = 'Wraith_Idle'
def flat(P, side):
    V, F = grid(np.asarray(P)); C = sum(np.cross(V[f[1]] - V[f[0]], V[f[2]] - V[f[0]]) @ np.asarray(side, float) for f in F); return V, (F if C > 0 else [f[::-1] for f in F])
def out(V, F, zc=.045):
    C = np.array([V[list(f)].mean(0) - [0, 0, zc] for f in F]); N = np.array([np.cross(V[f[1]] - V[f[0]], V[f[2]] - V[f[0]]) for f in F]); C[:, 1] = 0; return F if (C * N).sum() > 0 else [f[::-1] for f in F]
p, d = r.P['Weapon'], nz([0, 1, .12]); hold = {'R': S.grip(r, 'R', 'Weapon', p, d, clip)}
for q in S.pieces(r, hold, legs=False, jaw=17):
    if q['bone'] in ('Hips', 'Abdomen', 'Torso', 'Chest') or q['bone'].startswith(('Shoulder', 'UpperArm')): continue
    V, F, low = q['V'], q['F'], None
    if np.mean(np.asarray(V)[:, 1]) < 1.40 : continue
    if q['name'] == 'Skull': low = solid(V, F); V, F, _ = decimate(V, F, 60000)
    U.add(q['name'], (V, F), 'teeth' if 'Teeth' in q['name'] else 'bone_dark', q['bone'], q['tri'], g2=q['g2'], g3=q['g3'], dens=1.3 if q['bone'] == 'Head' else 1.0, imp=1.3, low=low)
for s in (-1, 1): U.add(f'Eye{s}', ball((s * .0385, 1.677, .137), .0215, 12, 9), 'mint', 'Head', 60, dens=.6, imp=3, g3=(f'eye{s}', 'hull', 8))
trunk = lambda V: (lambda h, t: U.w(Chest=t, Torso=(1 - t) * (1 - h), Hips=h))(smooth(-V[:, 1], -1.18, -1.00), smooth(V[:, 1], 1.28, 1.42))
# robe: chest to tail, twisting back into points; two torn layers over a faint inner light
def robe(name, mat, rad, y0, y1, amp, n, seed, depth, tri, imp=1.4, twist=2.2, freq=7, back=.24):
    nx, ny = 132, 90; th = np.linspace(0, 2 * np.pi, nx, endpoint=False); P = []
    for v in np.linspace(0, 1, ny):
        y = y0 + (y1 - y0) * v; w = np.interp(y, [.10, .25, .45, .70, .95, 1.15, 1.35, 1.46, 1.52], [.018, .055, .120, .185, .215, .190, .195, .165, .090]) * rad; t_ = smooth(-y, -1.0, -.1); zc = .045 - back * t_ ** 1.5; xc = .10 * t_ ** 1.6 * np.sin(2.0 * t_ + seed * .0)
        f = amp * (.35 + smooth(-y, -1.35, -.70)); q = th + twist * t_; k = 1 + f * (np.sin(n * q + .8 * np.sin(3 * th + seed)) + .45 * np.sin(2 * n * q + 1.7 * seed + 6 * v)) ; P.append(np.stack([xc + np.sin(th) * w * k, np.full(nx, y), zc + np.cos(th) * w * k * .82], 1))
    V, F = grid(np.array(P), True); V = V + .010 * np.stack([fbm(V, 7, 3, seed), 0 * V[:, 0], fbm(V, 7, 3, seed + 5)], 1); tv, u = np.repeat(np.linspace(0, 1, ny), nx), np.tile(np.linspace(0, 1, nx, endpoint=False), ny); V, F, _ = cloth.tear(V, F, tv, seed, depth, freq, .05, u); F = out(V, F); U.add(name, (V, F), mat, trunk, tri, sheet=True, th=.007, imp=imp, dens=1.0)
robe('Robe', 'ghost', 1.10, 1.52, .30, .085, 9, 3, .42, 3300, 1.8); robe('Under', 'ghost', .92, 1.10, .10, .11, 7, 8, .55, 1700, 1.2, 3.0, 6); robe('Glow', 'mint_dim', .70, .95, .04, .12, 5, 12, .60, 700, 1.0, 3.6, 5)
# wisps that trail off the tail
W = np.random.default_rng(5)
for k in range(7):
    a = k * .9 + .3; c = np.array([np.sin(a) * .17, .72 - .10 * W.random(), .0 + np.cos(a) * .13]); e = np.array([.10 + np.sin(a) * .10, .10 + .22 * W.random(), -.26 + np.cos(a) * .10 - .12 * W.random()]); pts = bez([c, c + [np.sin(a) * .06, -.18, np.cos(a) * .05], (c + e) / 2 + [0, -.08, 0], e + [.03, .05, .06], e], 18); X = nz([np.cos(a), .0, -np.sin(a)]); w = np.interp(np.linspace(0, 1, 18), [0, .3, .8, 1], [.045, .040, .018, .001])
    U.add(f'Wisp{k}', flat([[q + X * s_ * w_ + nz([np.sin(a), 0, np.cos(a)]) * .012 * np.sin(4 * s_ + i * .5) for s_ in (-1, -.4, .4, 1)] for i, (q, w_) in enumerate(zip(pts, w))], (np.sin(a), 0, np.cos(a))), 'ghost' if k % 2 else 'mint_dim', 'Hips', 60, sheet=True, th=.004, dens=.8, g2=('drop',) if k % 2 else None, g3=('drop',))
# wide sleeves, longer underneath, torn at the cuff
for s, sx in (('L', 1), ('R', -1)):
    ws = hold.get(s); El = r.P['LowerArm.' + s]; wr = np.array([sx * .575, 1.434, .084]); end = ws[2] if ws else wr; sg = S.seg(El, wr, El, end); nx, ny = 64, 60; th = np.linspace(0, 2 * np.pi, nx, endpoint=False); P = []
    for v in np.linspace(0, 1, ny):
        x = .10 + .47 * v; w = np.interp(v, [0, .3, .55, .85, 1], [.098, .076, .080, .112, .130]); z = np.interp(x, [.15, .334, .57], [.050, .054, .084]); k = 1 + .085 * np.sin(6 * th + 5 * v) * (.4 + v) + .05 * np.sin(11 * th - 8 * v); P.append(np.stack([np.full(nx, sx * x) + sx * .05 * v * np.maximum(-np.cos(th), 0), 1.430 + np.cos(th) * w * k - .035 * v * v, z + np.sin(th) * w * k], 1))
    V, F = grid(np.array(P), True); V = V + .012 * np.stack([0 * V[:, 0], fbm(V * [2.2, 1, 1], 9, 3, 4), fbm(V * [2.2, 1, 1], 9, 3, 9)], 1); tv, u = np.repeat(np.linspace(0, 1, ny), nx), np.tile(np.linspace(0, 1, nx, endpoint=False), ny); V, F, _ = cloth.tear(V, F, tv, 5 + sx, .24, 7, .03, u); f0 = F[len(F) // 2]; nn = np.cross(V[f0[1]] - V[f0[0]], V[f0[2]] - V[f0[0]]); F = F if nn @ (V[f0[0]] - [V[f0[0]][0], 1.43, .06]) > 0 else [f[::-1] for f in F]
    X0 = np.abs(V[:, 0]); t = smooth(X0, .30, .39)[:, None]; V = V * (1 - t) + sg(V) * t
    def aw(Q, s=s, tr=__import__('scipy.spatial').spatial.cKDTree(V), X0=X0): x = X0[tr.query(Q)[1]]; l = smooth(x, .28, .39); c = 1 - smooth(x, .10, .19); return U.w(**{'LowerArm.' + s: l, 'UpperArm.' + s: (1 - l) * (1 - c), 'Chest': c})
    U.add('Sleeve' + s, (V, F), 'ghost', aw, 1500, sheet=True, th=.007, imp=1.5)
# deep hood, its rim folded and its point fallen back
nx, ny = 88, 44; th = np.linspace(0, 2 * np.pi, nx, endpoint=False); P = []
for v in np.linspace(0, 1, ny):
    z = .205 - .33 * v; w = np.interp(v, [0, .06, .3, .55, .8, .93, 1], [1.0, 1.05, 1.10, 1.06, .80, .45, .02]); up = np.maximum(np.cos(th), 0); k = 1 + .035 * np.sin(7 * th + 4 * v) * (1 - v) + .020 * np.sin(13 * th + 9 * v); P.append(np.stack([np.sin(th) * .134 * w * k * (1 - .15 * up), 1.690 + np.cos(th) * .185 * w * k * (1 + .06 * (np.cos(th) > 0)) - .02 * v - .055 * v ** 2, z + .035 * up ** 2 * (1 - v) - .06 * np.maximum(-np.cos(th), 0) * (1 - v)], 1))
V, F = grid(np.array(P), True); V = V + .010 * np.stack([fbm(V, 9, 3, 1), fbm(V, 9, 3, 2), fbm(V, 9, 3, 3)], 1); C = np.array([V[list(f)].mean(0) - [0, 1.69, .03] for f in F]); N = np.array([np.cross(V[f[1]] - V[f[0]], V[f[2]] - V[f[0]]) for f in F]); F = F if (C * N).sum() > 0 else [f[::-1] for f in F]; U.add('Hood', (V, F), 'ghost', 'Head', 1500, sheet=True, th=.009, imp=2.2, dens=1.2)
rm = np.array(P)[0]; U.add('HoodRim', tube(np.r_[rm, rm[:1]], .010, 8, (False, False)), 'ghost', 'Head', 420, dens=.8, imp=1.2, g3=('drop',))
# torn mantle in team colour over the shoulders, longer at the back
nx, ny = 120, 46; th = np.linspace(0, 2 * np.pi, nx, endpoint=False); P = []
for v in np.linspace(0, 1, ny): sd = np.abs(np.sin(th)); bk = np.maximum(-np.cos(th), 0); w = np.interp(v, [0, .12, .35, .65, 1], [.085, .125, .205, .250, .275]); y = 1.560 - np.interp(v, [0, .12, .35, .65, 1], [0, .025, .085, .19, .33]) * (1 + .50 * bk) + .045 * sd * np.sin(np.pi * min(v * 1.2, 1)); k = 1 + .055 * np.sin(13 * th + 2 * np.sin(2 * th)) * v; P.append(np.stack([np.sin(th) * w * k, y, .045 + np.cos(th) * w * k * .80], 1))
V, F = grid(np.array(P), True); V = V + .008 * np.stack([fbm(V, 11, 3, 6), fbm(V, 11, 3, 7), fbm(V, 11, 3, 8)], 1); tv, u = np.repeat(np.linspace(0, 1, ny), nx), np.tile(np.linspace(0, 1, nx, endpoint=False), ny); V, F, _ = cloth.tear(V, F, tv, 21, .34, 9, .03, u); F = out(V, F)
def mw(Q): a = smooth(np.abs(Q[:, 0]), .13, .25) * .45; l = Q[:, 0] > 0; return U.w(Chest=1 - a, **{'UpperArm.L': a * l, 'UpperArm.R': a * ~l})
U.add('Mantle', (V, F), 'team', mw, 1700, sheet=True, th=.008, imp=2.4, dens=1.1)
# sash tail and chain at the waist, debt tag
t = np.linspace(0, 2 * np.pi, 60); ch = np.stack([np.sin(t) * .232, 1.02 + .03 * np.sin(t + 1), .045 + np.cos(t) * .195], 1); U.add('Chain', chain(ch, .046, .0058), 'iron', 'Hips', 800, dens=.55, g2=('chain', 'hull', 18), g3=('drop',))
for k, (x, y1, w) in enumerate(((-.06, .46, .062), (.055, .56, .050))):
    n = 30; P = np.array([[(x + e * w * (1 + .25 * v) + .02 * np.sin(5 * v + k), 1.035 + (y1 - 1.035) * v, .245 + .012 * np.sin(e * 5 + v * 7) - .15 * smooth(v, .1, 1.1) ** 1.4 + .015 * np.sin(6 * v)) for e in np.linspace(-1, 1, 14)] for v in np.linspace(0, 1, n)]); V, F = flat(P, (0, 0, 1)); V, F, _ = cloth.tear(V, F, np.repeat(np.linspace(0, 1, n), 14), 31 + k, .22, 2.5, .0, np.tile(np.linspace(0, 1, 14), n)); U.add(f'SashEnd{k}', (V, F), 'team', 'Hips', 240, sheet=True, th=.006, imp=1.6)
props.tag(U, (.15, .95, .205), ry(30), 'Hips')
# crook staff with the ghost lantern
R = frame(d, (0, 0, 1)); at = lambda q: tf(q, R, p); y = np.linspace(-.52, .80, 34); U.add('Staff', at(tube(np.stack([.006 * np.sin(y * 9), y, .006 * np.cos(y * 7)], 1), .0165 + .002 * np.sin(y * 31), 10)), 'wood_dark', 'Weapon', 420, dens=.7, g2=('staff', 'prism', 5), g3=('staff', 'prism', 3))
cr = bez([(0, .74, 0), (0, .88, -.01), (0, .985, .035), (0, .985, .14), (0, .90, .185), (0, .865, .150), (0, .885, .128)], 30); U.add('Crook', at(tube(cr, np.interp(np.linspace(0, 1, 30), [0, .7, 1], [.0145, .011, .006]), 9)), 'blackiron', 'Weapon', 260, dens=.8, g2=('crook', 'hull', 18), g3=('crook', 'hull', 8)); U.add('Bands', at(join(*[lathe([(.016, a), (.021, a), (.021, a + .025), (.016, a + .025)], 14) for a in (-.52, .30, .72)])), 'verdigris', 'Weapon', 120, dens=.7, g2=('drop',), g3=('drop',))
hk = at((np.array([(0, .868, .165)]), []))[0][0]; props.lantern(U, hk - [0, .045, 0], 'Weapon', 1.55, glow='mint', metal='verdigris')
n = 22; sp = at((np.array([(0, .66, 0)]), []))[0][0]; P = np.array([[sp + [-.018 - .20 * v + .0 * e, -.02 - .10 * v ** 2 + e * .085 * (1 - .35 * v), .012 * np.sin(8 * v + e)] for e in np.linspace(-1, 1, 9)] for v in np.linspace(0, 1, n)]); V, F = flat(P, (0, 0, 1)); V, F, _ = cloth.tear(V, F, np.repeat(np.linspace(0, 1, n), 9), 41, .4, 2.5, .0, np.tile(np.linspace(0, 1, 9), n)); U.add('Pennon', (V, F), 'team', 'Weapon', 180, sheet=True, th=.005, imp=2)
if __name__ == '__main__': U.build(sys.argv[1] if len(sys.argv) > 1 else '/tmp/cc/out/lantern-wraiths')
