"""Bound Dead: summoned rabble. Dark weathered bones in a torn burial shroud, chained and padlocked, a rusty short sword."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from build import *; from geo import *; import skeleton as S, props, cloth
U = Unit('Bound Dead', 'concord/bound-dead/bound-dead.glb'); r = U.rig; clip = 'Idle_Sword'
M = r.pose(clip, .25) @ r.ibm; wr = M[r.i['Wrist.R']]; d = nz(np.linalg.inv(wr)[:3, :3] @ nz([.12, .42, .9])); p = r.P['Wrist.R'] + [-.095, -.03, .0]
hold = {'R': S.grip(r, 'R', 'Wrist.R', p, d, clip, .25)}; bones = S.pieces(r, hold, jaw=15)
for q in bones:
    V, F, low = q['V'], q['F'], None
    if q['name'] == 'Skull': low = solid(V, F); V, F, _ = decimate(V, F, 60000)
    U.add(q['name'], (V, F), 'teeth' if 'Teeth' in q['name'] else 'bone_dark', q['bone'], q['tri'], g2=q['g2'], g3=q['g3'], dens=1.35 if q['bone'] == 'Head' else 1.0, imp=1.5 if q['name'] == 'Skull' else 1, low=low)
for s in (-1, 1): U.add(f'Eye{s}', ball((s * .0385, 1.677, .118), .0135, 10, 7), 'mint_dim', 'Head', 40, dens=.5, imp=2, g3=(f'eye{s}', 'hull', 6))
near = [q for q in bones if q['bone'] in ('Torso', 'Chest', 'Hips', 'Shoulder.L', 'Shoulder.R', 'Abdomen', 'UpperLeg.L', 'UpperLeg.R')]; cols = [decimate(np.asarray(q['V']), q['F'], 260)[:2] for q in near if len(q['F']) > 900]
def outward(V, F, c=(0, 1.2, .04)):
    C = np.array([V[list(f)].mean(0) - c for f in F]); N = np.array([np.cross(V[f[1]] - V[f[0]], V[f[2]] - V[f[0]]) for f in F]); C[:, 1] = 0; return F if (C * N).sum() > 0 else [f[::-1] for f in F]
def sh_w(V):
    h = smooth(V[:, 1], 1.50, 1.60); t = smooth(V[:, 1], 1.26, 1.42) * (1 - h); hp = smooth(-V[:, 1], -1.10, -.92); lg = smooth(-V[:, 1], -.90, -.60) * .5; l = smooth(V[:, 0], -.09, .09); to = np.maximum(1 - h - t - hp, 0); return U.w(Head=h, Chest=t, Torso=to, Hips=hp * (1 - lg), **{'UpperLeg.L': hp * lg * l, 'UpperLeg.R': hp * lg * (1 - l)})
# ---- burial shroud: a cowl over the skull that runs down the back as a long torn sheet
nx, ny = 60, 60; th = np.linspace(-2.0, 2.0, nx); yy = np.linspace(0, 1, ny); P = []
for v in yy:
    for t in th:
        if v < .16: k = v / .16; a = .12 + k * (np.pi / 2 - .12); P.append((np.sin(t) * .140 * np.sin(a), 1.72 + .165 * np.cos(a), .030 - np.cos(t) * .150 * np.sin(a)))
        else:
            k = (v - .16) / .84; R_ = np.interp(k, [0, .12, .22, .32, 1], [1, .92, 1.25, 1.55, 1.75]); f = .016 * np.sin(t * 9 + k * 3) * k ** .5; P.append((np.sin(t) * (.140 * R_ + f), 1.72 - 1.20 * k, .030 - np.cos(t) * (.150 * R_ * (.9 + .15 * k) + f)))
V, F = grid(np.array(P).reshape(ny, nx, 3)); pin = (np.repeat(yy, nx) < .13).astype(float); V = cloth.drape(V, F, pin, cols, 40); V, F, tv, u_ = cloth.refine(V, ny, nx, 3); V, F, _ = cloth.tear(V, F, tv, 4, .30, 10, .09, u_); F = outward(V, F); U.add('Shroud', (V, F), 'linen', sh_w, 2300, sheet=True, th=.007, dens=1.0, imp=1.5)
# ---- waist rags
def rag_w(V): dn = smooth(-V[:, 1], -.97, -.66) * .85; l = smooth(V[:, 0], -.07, .07); return U.w(Hips=1 - dn, **{'UpperLeg.L': dn * l, 'UpperLeg.R': dn * (1 - l)})
nx, ny = 84, 34; th = np.linspace(0, 2 * np.pi, nx, endpoint=False); P = np.array([[(np.sin(t) * (.155 + .085 * v + .014 * np.sin(t * 15) * v), 1.045 - .52 * v, .030 + np.cos(t) * (.112 + .085 * v + .014 * np.cos(t * 15) * v)) for t in th] for v in np.linspace(0, 1, ny)]); V, F = grid(P, True); pin = (np.repeat(np.arange(ny), nx) == 0).astype(float); V = cloth.drape(V, F, pin, cols, 34, gap=.008); V, F, tv, u_ = cloth.refine(V, ny, nx, 3, True); V, F, _ = cloth.tear(V, F, tv, 11, .66, 8, .05, u_); F = outward(V, F); U.add('Rags', (V, F), 'team', rag_w, 1300, sheet=True, th=.006, imp=1.7)
t = np.linspace(0, 2 * np.pi, 60); core = np.stack([np.sin(t) * .168, 1.040 + .006 * np.sin(3 * t), .030 + np.cos(t) * .126], 1)
U.add('Rope', join(*[tube(core + .0085 * (np.cos(t * 26 + q)[:, None] * nz(core * [1, 0, 1]) + np.sin(t * 26 + q)[:, None] * [0, 1, 0]), .0075, 6, (False, False)) for q in (0, 2.1, 4.2)]), 'leather', 'Hips', 420, dens=.8, g2=('rope', 'hull', 24), g3=('drop',))
# team strip bound across the ribs so that the side reads from the front
t = np.linspace(0, 1, 40); mid = bez([(-.095, 1.475, -.055), (-.118, 1.500, .035), (-.085, 1.435, .155), (.0, 1.32, .195), (.085, 1.19, .180), (.160, 1.075, .085), (.150, 1.06, -.02)], 40); T = np.gradient(mid, axis=0); out_ = nz(np.stack([mid[:, 0], np.interp(t, [0, .2, .4, 1], [1.5, 1.2, .1, 0]) * .1, mid[:, 2] - .035], 1)); X = nz(np.cross(T, out_)); V, F = grid(np.array([[m + x * e * .046 + o * (.010 * np.sin(e * 5 + i * .28) + .006) for e in np.linspace(-1, 1, 9)] for i, (m, x, o) in enumerate(zip(mid, X, out_))])); f0 = F[len(F) // 2]; nn = np.cross(V[f0[1]] - V[f0[0]], V[f0[2]] - V[f0[0]]); F = F if nn[2] > 0 else [f[::-1] for f in F]
U.add('Sash', (cloth.puff(V, .004, 25, 2), F), 'team', lambda V: (lambda a, h: U.w(Chest=a, Torso=(1 - a) * (1 - h), Hips=h))(smooth(V[:, 1], 1.30, 1.42), smooth(-V[:, 1], -1.12, -.98)), 260, mods=[('SUBSURF', dict(levels=2))], sheet=True, th=.006, dens=1.1, imp=1.5)
# ---- chains round the ribs with a padlock, a shackle and broken chain on each ankle and the left wrist
for k, (y, dy, ph) in enumerate(((1.30, .10, .3), (1.19, -.08, 0))):
    t = np.linspace(0, 2 * np.pi, 70); U.add(f'Chain{k}', chain(np.stack([np.sin(t) * (.176 + .012 * k), y + dy * np.sin(t + ph) - .015 * np.cos(t), .046 + np.cos(t) * (.150 + .006 * k)], 1), .044, .0055), 'rust', 'Torso', 900, dens=.55, g2=(f'chain{k}', 'hull', 20), g3=('drop',))
props.padlock(U, (.02, 1.165, .222), rx(-6) @ rz(8), 'Torso', 1.7, mat='iron')
for s, sx in (('L', 1), ('R', -1)):
    U.add('Shackle' + s, lathe([(.040, .125), (.047, .125), (.049, .143), (.047, .161), (.040, .161), (.040, .125)], 20, (sx * .121, 0, .026)), 'iron', 'LowerLeg.' + s, 130, dens=.8, g3=('drop',)); U.add('Broken' + s, chain(bez([(sx * .165, .14, .02), (sx * .20, .07, .0), (sx * .19, .016, -.05), (sx * .17, .012, -.13)], 14), .036, .0045), 'rust', 'LowerLeg.' + s, 240, dens=.5, g2=('drop',), g3=('drop',))
a = r.P['Wrist.L'] + [-.03, 0, 0]; U.add('Cuff', tf(lathe([(.030, -.02), (.038, -.02), (.040, 0), (.038, .02), (.030, .02), (.030, -.02)], 18), rz(90), a), 'iron', 'LowerArm.L', 120, dens=.8, g3=('drop',)); props.tag(U, a + [0, -.10, .012], np.eye(3), 'LowerArm.L')
# ---- short sword, notched and rusty
R = frame(d, np.linalg.inv(wr)[:3, :3] @ [1., 0, 0]); at = lambda m: tf(m, R, p); prof = [(.062, .024), (.10, .025), (.22, .027), (.245, .023), (.262, .027), (.40, .030), (.415, .025), (.43, .030), (.55, .027), (.66, .017), (.74, .001)]
U.add('Blade', at(blade(prof, .0055)), 'rust', 'Wrist.R', 110, dens=1.0, imp=3, g3=('sword', 'hull', 10)); U.add('Guard', at(join(box((0, .055, 0), (.150, .016, .022)), ball((.078, .055, 0), .013, 10, 8), ball((-.078, .055, 0), .013, 10, 8))), 'iron', 'Wrist.R', 90, mods=[], dens=.9, g3=('drop',)); U.add('Handle', at(tube([(0, y, 0) for y in np.linspace(-.075, .05, 22)], .0135 + .0012 * (np.arange(22) % 2), 10)), 'leather_dark', 'Wrist.R', 90, dens=.7, g3=('drop',)); U.add('Pommel', at(ball((0, -.09, 0), .020, 12, 9)), 'iron', 'Wrist.R', 50, dens=.7, g3=('drop',))
if __name__ == '__main__': U.build(sys.argv[1] if len(sys.argv) > 1 else '/tmp/cc/out/bound-dead')
