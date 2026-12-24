"""The Insolvent (hero): a hulk sewn together from debtors. Patches of dead skin with thick stitches, iron manacles with ball and chain,
crossed chains with big padlocks, a slit of ghost light down the belly, a torn team banner on the back and a team waist cloth."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from build import *; from human import *; import props
U = Unit('The Insolvent', 'concord/the-insolvent/the-insolvent.glb'); r = U.rig; U.tint = (.46, .58, .47); clip = 'Insolvent_Idle'
m = Man(U, 'old_caucasian_male/old_lightskinned_male_diffuse.png', age=.75, muscle=1.0, weight=1.0, mods={'chin/chin-prominent-incr': 1, 'chin/chin-width-incr': 1, 'chin/chin-jaw-drop-incr': .8, 'forehead/forehead-scale-vert-decr': .8, 'head/head-square': 1, 'nose/nose-flaring-incr': 1, 'nose/nose-width3-incr': 1, 'neck/neck-scale-horiz-incr': 1, 'eyebrows/eyebrows-trans-down': 1})
for s in 'LR': m.hand(s, None, curl=(48, 62, 40), tri=1100)
UPA = .115      # arms sit higher in the rest pose, so that they hang clear of the barrel chest
hands = U.parts[-2:]; i = r.i
for q, sx in zip(hands, (1, -1)):
    w = np.array([sx * .575, 1.434, .084]); f = lambda V: (np.asarray(V) - w) * [1.55, 2.15, 1.95] + w + [sx * .03, UPA, 0]; q['V'] = f(q['V']); q['low'] = (f(q['low'][0]), q['low'][1]); q['g3'] = ('hand%d' % sx, 'hull', 14); q['imp'] = 1.4
# ---- swell the body round its bones, bone by bone, blended by the skin weights
V0 = m.V.copy(); P = r.P; new = np.zeros_like(V0)
def axis(a, b, V): t = np.clip(((V - a) @ (b - a)) / ((b - a) @ (b - a)), -.3, 1.2)[:, None]; return a + (b - a) * t
def swell(n, V):
    y = V[:, 1:2]; s = n[-1]; sx = 1 if s == 'L' else -1
    if n in ('Head', 'Neck'): k = 1.36 if n == 'Head' else 1.7; c = np.array([0, 1.60, .055]); return (V - c) * [k, 1.22, k] + c + [0, .0, .075]
    if n.startswith('Upper' + 'Arm'): a = axis(P['UpperArm.' + s], P['LowerArm.' + s], V); return a + (V - a) * [1, 2.05, 2.0] + [0, UPA, 0]
    if n.startswith(('LowerArm', 'Wrist')): a = axis(P['LowerArm.' + s], P['Wrist.' + s], V); return a + (V - a) * [1, 2.25, 2.15] + [0, UPA, 0]
    if n.startswith('UpperLeg'): a = axis(P['UpperLeg.' + s], P['LowerLeg.' + s], V); return a + (V - a) * [1.55, 1, 1.65] + [sx * .050, 0, 0]
    if n.startswith('LowerLeg'): a = axis(P['LowerLeg.' + s], P['Foot.' + s], V); return a + (V - a) * [1.75, 1, 1.75] + [sx * .050, 0, 0]
    if n.startswith('Foot'): a = np.array([sx * .121, 0, .05]); return (V - a) * [1.65, 1.45, 1.40] + a + [sx * .050, 0, 0]
    c = np.array([0, 1.2, .035]); kx = np.interp(y, [.85, 1.05, 1.25, 1.42, 1.55], [1.65, 1.85, 1.80, 1.80, 1.5]); kz = np.interp(y, [.85, 1.05, 1.25, 1.42, 1.55], [1.65, 1.85, 1.75, 1.60, 1.5]); return np.concatenate([V[:, :1] * kx, y + .03 * smooth(y, 1.3, 1.5), (V[:, 2:] - .035) * kz + .035], 1)
for n in r.names:
    w = m.W[:, i[n]]
    if w.max() > 0: new += w[:, None] * swell(n, V0)
hump = np.exp(-((new[:, 1] - 1.47) / .13) ** 2 - (new[:, 0] / .22) ** 2) * (new[:, 2] < .02) * (m.headw < .5); new += np.outer(hump, [0, .045, -.075])
for _ in range(5): new += .5 * (m.A @ new - new); new -= .47 * (m.A @ new - new)
body = (m.headw < .5) & (np.abs(new[:, 0]) < .62); new += (nz(new - [0, 1.2, .04]) * (.012 * fbm(new, 5, 3, 3) * body)[:, None])
eyes = [swell('Head', e[None])[0] for e in m.eye]; m.V = new; fn = np.cross(new[m.tri[:, 1]] - new[m.tri[:, 0]], new[m.tri[:, 2]] - new[m.tri[:, 0]]); N = np.zeros_like(new); [np.add.at(N, m.tri[:, k], fn) for k in range(3)]; m.N = nz(N)
head = (m.headw > .5) & (new[:, 1] > 1.52); m.skin_piece('Face', head, 2600, m.w(m.headw > .3), dens=1.35, imp=1.8, g3=('head', 'hull', 40)); hand_ = np.abs(new[:, 0]) > .60; near = m.A @ (m.A @ head.astype(float)) > 0
m.skin_piece('Body', (~head | near) & ~hand_ & (m.leg < .7) | near & ~head, 4300, m.w(), dens=1.0, imp=1.7); m.skin_piece('Legs', (m.leg > .3) & (new[:, 1] < .66), 1500, m.w(m.leg > .2), imp=1.3)
for s, e in zip('LR', eyes): U.add('Eye' + s, ball(e + [0, 0, -.001], .0185, 14, 10), 'mint', 'Head', 60, dens=.9, imp=3, g3=('eye' + s, 'hull', 8))
# ---- where the skin is: rays towards the spine
trunk = m.arm < .5; Fb = [tuple(t) for t in m.tri if trunk[t].all()]; T = BVHTree.FromPolygons(new.tolist(), Fb)
def surf(a, y, off=0.0):
    d = np.array([np.sin(a), 0, np.cos(a)]); h = T.ray_cast(Vector(d * 1.2 + [0, y, .035]), Vector(-d)); q = np.array(h[0]) if h[0] is not None else d * .35 + [0, y, .035]; return q + d * off
sm = lambda P, k=3: np.array([P[max(0, j - k):j + k + 1].mean(0) for j in range(len(P))])
# ---- sewn-on patches: a piece of the body itself, lifted, in another skin, with thick stitches round its edge
rng = np.random.default_rng(7); wb = m.w(); sc = []
def patch(c, R, mat, k):
    d = np.linalg.norm((new - c) * [1, .8, 1], axis=1) * (1 + .25 * fbm(new, 6, 2, k)); mk = (d < R) & (m.N @ m.N[np.argmin(np.linalg.norm(new - c, axis=1))] > .05); V, F, u = m.cut(new + m.N * .007, mk)
    if len(F) < 6: return
    V, F = cloth.fine(V, F, 2); e = {}; [e.__setitem__((f[a], f[(a + 1) % len(f)]), 1) for f in F for a in range(len(f))]; nx_ = {a: b for a, b in e if (b, a) not in e}; best = []; left = set(nx_)
    while left:
        a = left.pop(); L = [a]
        while nx_.get(L[-1]) in left: left.remove(nx_[L[-1]]); L.append(nx_[L[-1]])
        best = L if len(L) > len(best) else best
    U.add(f'Patch{k}', (V, F), mat, wb, 260, mods=[('SOLIDIFY', dict(thickness=.007, offset=-1))], imp=.8, dens=1.0, g2=('drop',), g3=('drop',)); L = sm(V[best]); c = L.mean(0); s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(L, axis=0), axis=1))]; n = max(6, int(s[-1] / .034)); q = np.stack([np.interp(np.linspace(0, s[-1], n, endpoint=False), s, L[:, j]) for j in range(3)], 1); t = nz(np.roll(q, -1, 0) - np.roll(q, 1, 0)); Nn = m.N[cKDTree(new).query(q)[1]]; x = np.cross(t, Nn)
    for a, b, o in zip(q, x, Nn): z = .019 * rng.uniform(.8, 1.2); sc.append(tube([a - b * z + o * .000, a - b * z * .5 + o * .010, a + b * z * .5 + o * .010, a + b * z - o * .004], .0034, 5))
for k, (a, y, R, mat) in enumerate(((.55, 1.33, .155, 'flesh2'), (-.75, 1.08, .150, 'flesh'), (-.45, 1.40, .10, 'flesh2'), (1.25, 1.12, .15, 'flesh'), (2.5, 1.33, .17, 'flesh2'), (-2.3, 1.15, .18, 'flesh'))): patch(surf(a, y), R, mat, k)
for k, (c, R, mat) in enumerate((((.27, 1.60, .13), .10, 'flesh'), ((-.42, 1.58, .16), .10, 'flesh2'), ((-.25, 1.52, .20), .08, 'flesh'), ((.45, 1.62, .02), .10, 'flesh2'), ((.20, .40, .17), .09, 'flesh2'), ((-.18, .30, .16), .09, 'flesh'), ((.09, 1.80, .10), .075, 'flesh2'))): patch(np.array(c), R, mat, k + 10)
# seam and slit of ghost light down the belly
ys = np.linspace(1.36, .96, 34); mid = sm(np.array([surf(.10 * np.sin(j * .35) * .4, y, .004) for j, y in enumerate(ys)])); w = .016 * np.sin(np.pi * np.linspace(0, 1, 34)) ** .6 + .001; U.add('Slit', flat([[c + [e * w_, 0, 0] for e in (-1, 0, 1)] for c, w_ in zip(mid, w)], (0, 0, 1)), 'mint', m.spine_w, 90, dens=1.0, imp=3, g3=('slit', 'hull', 6)); 
for sx in (-1, 1): U.add(f'Lip{sx}', tube(mid + np.stack([sx * (w + .006), 0 * w, 0 * w + .002], 1), .010, 7), 'flesh2', m.spine_w, 200, dens=.8, g2=('drop',), g3=('drop',))
for c, w_ in list(zip(mid, w))[2:-1:3]: sc.append(tube([c + [-w_ - .024, .004, -.004], c + [-w_ - .012, .002, .013], c + [0, 0, .015], c + [w_ + .012, -.002, .013], c + [w_ + .024, -.004, -.004]], .0042, 6))
hy = np.linspace(-1, 1, 9); hd = new[head]; fz = lambda x, y: hd[(np.abs(hd[:, 0] - x) < .02) & (np.abs(hd[:, 1] - y) < .02), 2].max(initial=.2); U.add('Stitches', join(*sc), 'ink', wb, 1500, dens=.45, g2=('drop',), g3=('drop',))
# ---- chains crossed over the chest and back, padlocks
aw = np.linspace(-np.pi, np.pi, 90)
for k, sg_ in enumerate((1, -1)): L = sm(np.array([surf(a, 1.22 + sg_ * .20 * np.sin(a), .022) for a in aw]), 4); U.add(f'Chain{k}', chain(L, .092, .0125, 14, 6), 'rust' if k else 'iron', m.spine_w, 1300, dens=.55, imp=1.3, g2=(f'chain{k}', 'hull', 36), g3=('drop',))
props.padlock(U, surf(-.62, 1.16, .055), ry(-35) @ rx(-6), 'Torso', 3.1, 'Lock', 'iron'); props.padlock(U, surf(.62, 1.30, .05), ry(35) @ rz(12), 'Torso', 2.1, 'Lock2', 'brass'); props.padlock(U, surf(np.pi, 1.22, .05), ry(180) @ rz(-8), 'Torso', 2.4, 'Lock3', 'iron'); props.tag(U, surf(-.52, 1.06, .03), ry(-28) @ rz(6), 'Torso', size=(.13, .20)); props.tag(U, surf(2.3, 1.36, .03), ry(130), 'Torso', size=(.11, .17), name='Tag2', ribbon=False)
# ---- manacles, and a ball on a chain that hangs down in the idle stance
for s, sx in (('L', 1), ('R', -1)):
    w = np.array([sx * .555, 1.434 + UPA, .083]); rr = max(.075, np.quantile(np.linalg.norm((new - w)[(np.abs(new[:, 0] - w[0]) < .04)][:, 1:], axis=1), .9)) + .006; U.add('Manacle' + s, tf(lathe([(rr, -.052), (rr + .020, -.052), (rr + .024, -.036), (rr + .014, -.028), (rr + .014, .028), (rr + .024, .036), (rr + .020, .052), (rr, .052), (rr, -.052)], 30), rz(90), w), 'iron', 'LowerArm.' + s, 380, dens=.8, g3=('drop',))
    M = r.pose(clip, 0) @ r.ibm; dn = nz(np.linalg.inv(M[i['LowerArm.' + s]])[:3, :3] @ [sx * .12, -1., -.10]); ou = nz(np.cross(dn, [0, 0, 1.])); st = w + nz(dn - [np.sign(dn[0]) * abs(dn[0]) * .8, 0, 0]) * (rr + .02); L = bez([st, st + dn * .16, st + dn * .30 + ou * .02, st + dn * .40], 16); U.add('Links' + s, chain(L, .066, .0095, 12, 6), 'rust', 'LowerArm.' + s, 420, dens=.5, g2=('links' + s, 'hull', 14), g3=('ball' + s, 'hull', 14)); U.add('Ball' + s, tf(join(ball((0, 0, 0), .098, 22, 16), ring((0, .108, 0), .022, .007, (0, 0, 1), 14, 6)), frame(-dn), st + dn * .50), 'blackiron', 'LowerArm.' + s, 380, dens=.8, g3=('ball' + s, 'hull', 14))
for s, sx in (('L', 1), ('R', -1)): U.add('Shackle' + s, tf(lathe([(.080, -.03), (.100, -.03), (.104, 0), (.100, .03), (.080, .03), (.080, -.03)], 26), None, (sx * .171, .135, .062)), 'rust', 'LowerLeg.' + s, 180, dens=.7, g3=('drop',))
# ---- torn breeches, rope belt, team waist cloth, back banner, trailing scroll of debts
m.garment('Breeches', (new[:, 1] < 1.00) & (new[:, 1] > .40 + .06 * fbm(new, 9, 2, 2)) & (m.arm < .2), 'wool_brown', off=.014, its=8, fold=.012, tri=1500, seed=4)
A = np.linspace(0, 2 * np.pi, 80); belt = sm(np.array([surf(a, .985, .030) for a in A]), 2); U.add('Rope', join(*[tube(belt + .016 * (np.cos(np.arange(80) * .9 + q)[:, None] * nz(belt * [1, 0, 1]) + np.sin(np.arange(80) * .9 + q)[:, None] * [0, 1, 0]), .0145, 6, (False, False)) for q in (0, 2.1, 4.2)]), 'leather', 'Hips', 700, dens=.7, g2=('rope', 'hull', 24), g3=('drop',))
bx, bz_ = np.abs(belt[:, 0]).max(), np.ptp(belt[:, 2]) / 2; zc = (belt[:, 2].max() + belt[:, 2].min()) / 2; m.skirt('Waist', 'team', 1.000, .50, (bx, bz_), .045, .013, 15, frames=30, nx=100, ny=46, tri=2000, hem=.40, seed=3, imp=1.9, zc=zc, clear=.028)
nx, ny = 34, 60; vv = np.linspace(0, 1, ny); bk = [surf(np.pi, y, .055)[2] for y in np.linspace(1.50, .95, 20)]; P = np.array([[(e * (.225 - .03 * v), 1.56 - 1.12 * v, (np.interp(1.56 - 1.12 * v, np.linspace(.95, 1.50, 20), bk[::-1]) if v < .55 else min(bk[-1], min(bk)) - .02 * (v - .55)) - .018 * np.sin(e * 6 + v * 3) * (.3 + v) - .035) for e in np.linspace(-1, 1, nx)] for v in vv]); V, F = flat(P, (0, 0, -1)); V, F, _ = cloth.tear(V, F, np.repeat(vv, nx), 9, .22, 5, .03, np.tile(np.linspace(0, 1, nx), ny)); U.add('Banner', (V, F), 'team', lambda V: m.spine_w(V), 1100, mods=[('SUBSURF', dict(levels=1))], sheet=True, th=.008, imp=2.2)
b0 = np.array([0, 1.565, P[0, :, 2].mean()]); U.add('Pole', join(tube([b0 + [-.31, 0, 0], b0 + [0, .006, 0], b0 + [.31, 0, 0]], .017, 9), ball(b0 + [-.32, 0, 0], .030, 12, 8), ball(b0 + [.32, 0, 0], .030, 12, 8)), 'wood', 'Chest', 220, dens=.7, g3=('drop',))
n = 40; v_ = np.linspace(0, 1, n); c = bez([surf(1.9, .97, .06), surf(1.9, .97, .06) + [.03, -.30, -.04], surf(1.9, .97, .06) + [.03, -.62, -.12], surf(1.9, .97, .06) + [.05, -.90, -.22], surf(1.9, .97, .06) + [.05, -.945, -.42]], n); c[:, 1] = np.maximum(c[:, 1], .012); X = nz([-.33, 0, -.95]); S_ = np.array([[q + X * e * .072 + nz([.95, 0, -.33]) * .008 * np.sin(j * .5) for e in np.linspace(-1, 1, 7)] for j, q in enumerate(c)]); U.add('Scroll', flat(S_, (.95, .3, -.33)), 'paper', 'Hips', 260, sheet=True, th=.004, dens=1.1, g3=('drop',))
o = nz([.95, .1, -.33]); U.add('Ink', join(*[tube([S_[j, 1] + o * .0035, S_[j, 3] + o * .0035, S_[j, 5 - (j % 4 == 0) * 2] + o * .0035], .0022, 4) for j in range(3, 34, 2)]), 'ink', 'Hips', 100, dens=.4, g2=('drop',), g3=('drop',))
if __name__ == '__main__': U.build(sys.argv[1] if len(sys.argv) > 1 else '/tmp/cc/out/the-insolvent')
