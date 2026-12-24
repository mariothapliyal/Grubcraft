"""Crossbow Auditors: living Dutch merchants of the Concord. Tall black felt hat with a brass buckle, white ruff and cuffs, long split
black coat, team sash, amber lantern, red ledger, and a steel-bowed crossbow at the ready."""
from coat import *
U = U3('Crossbow Auditors', 'concord/crossbow-auditors/crossbow-auditors.glb'); U.clip = 'Auditor_Idle'; r = U.rig
M = Folk(U, 'a', dict(asian=.0, age=.72, muscle=.45, weight=.52, mods={'head/head-oval': .5, 'nose/nose-hump-incr': .7, 'cheek/l-cheek-bones-incr': .5, 'cheek/r-cheek-bones-incr': .5}), 'middleage_caucasian_male/middleage_lightskinned_male_diffuse.png', (.92, .82, .75))
# the crossbow's place, 20 degree dip, length and grips are today's, so that shared fight moves and bolts still line up
X0 = -.02; W0 = np.array([X0, 1.22, .27]); PT = rx(np.degrees(.35)); XB = lambda q: PT @ np.asarray(q, float) + W0
M.grip('R', 'Weapon', XB([0, -.058, -.14]), PT[:, 2], 'Auditor_Idle'); M.grip('L', 'Weapon', XB([0, -.014, .165]), PT[:, 2], 'Auditor_Idle')
M.head(stubble=.35); M.hair(top=1.735, back=.105, off=.014); M.tache(w=.044, r=.0062, curl=.016); M.beard(wide=.022, low=.150, up=.092, off=.014)
for s in 'LR':
    M.hand(s); M.forearm(s); M.sleeve(s, 'wool', x1=.545, r0=.088, r1=.060)
    # deep linen cuff with a scalloped edge, turned back over the sleeve
    sx = 1 if s == 'L' else -1; t = np.linspace(0, 2 * np.pi, 60, endpoint=False); G = np.array([np.stack([sx * (x + .006 * np.abs(np.sin(6 * t)) * (k == 0)), 1.434 + np.cos(t) * q * 1.06, .080 + np.sin(t) * q], 1) for k, (x, q) in enumerate(((.482, .070), (.488, .069), (.52, .064), (.556, .056), (.570, .051), (.568, .042)))]); V, F = axial(*grid(G, True)); U.add('Lace' + s, (M.armfix(V, s), F), 'lace', 'LowerArm.' + s, 260, mods=[('SUBSURF', dict(levels=1))], g2=('lace' + s, 'hull', 14), g3=('drop',))
M.shirt('wool', low=.92, neck=1.505, arm=.185, fold=.005); skirts(U, M, 1.045, .455, .125)
M.trousers('wool_grey', y1=.40, rk=.088, r1=.062); M.boots('leather_dark', r=.072, top=.43)
M.ring('Belt', (1.055, 1.010, 5), lambda a, t: .027 + .014 * np.sin(np.pi * np.clip(t, 0, 1)) ** .35, 'leather', 'Hips', 240, mods=[('SOLIDIFY', dict(thickness=.006, offset=-1))], g3=('drop',))
zf = float(on_trunk(M, [0.], [1.03], .044)[0, 2]); buckle(U, 'Buckle', (0, 1.032, zf), rx(0), 'Hips', (.066, .058))
tw = M.wt(M.m.arm < .5)
# coat front: placket, buttons, pocket flaps
p = on_trunk(M, np.full(24, .05), np.linspace(1.44, 1.06, 24), .026); band(U, 'Placket', p, .024, 'velvet', tw, 90, up=lambda i, q: np.array([.05, .1, 1]), g2=('drop',), g3=('drop',))
U.add('Buttons', join(*[ball(q + [0, 0, .010], .0095, 10, 6, (1, 1, .6)) for q in on_trunk(M, np.full(8, .05), np.linspace(1.42, 1.09, 8), .028)]), 'brass', tw, 150, g2=('drop',), g3=('drop',))
ruff(U)
hat = np.array([0, 1.712, .050]); T = rx(-6) @ rz(3)
at = felt_hat(U, [(.002, .338), (.050, .340), (.074, .332), (.082, .310), (.088, .20), (.0985, .07), (.1005, .012), (.112, .000), (.150, -.004), (.190, .004), (.212, .014)], hat, T)
hat_band(U, at, [(.098, .078), (.104, .072), (.107, .045), (.108, .018), (.102, .010)], 'team'); m = join(*[box((x, y, 0), z) for x, y, z in ((-.024, 0, (.008, .056, .009)), (.024, 0, (.008, .056, .009)), (0, .026, (.056, .008, .009)), (0, -.026, (.056, .008, .009)), (.004, 0, (.044, .005, .006)))]); U.add('HatBuckle', tf(tf(m, T, None), None, at([[0, .045, .117]])[0]), 'brass', 'Head', 110, mods=[('BEVEL', dict(width=.0015, segments=1, limit_method='ANGLE'))], g2=('drop',), g3=('drop',))
sash(U, M, [(.62, 1.385), (.30, 1.31), (-.25, 1.21), (-.95, 1.105), (-1.55, 1.055), (-2.2, 1.11), (-2.75, 1.23), (-3.2, 1.33), (-3.62, 1.41)], .040, [(.128, 1.475, -.040), (.135, 1.505, .020), (.125, 1.475, .085)], off=.040)
c = on_trunk(M, [-1.35], [1.045], .052)[0]; U.add('SashKnot', (lambda b: (cloth.puff(b[0], .006, 40), b[1]))(ball(c, .034, 16, 10, (.8, 1, 1.1))), 'team', 'Hips', 110, imp=1.4, g3=('drop',))
for k, (dz, ln) in enumerate(((.03, .34), (-.03, .27))): q = bez([c, c + [-.022, -.06, dz * .7], c + [-.045, -ln * .55, dz * 1.2], c + [-.075, -ln, dz * 1.8]], 14); band(U, f'SashTail{k}', q, np.interp(np.linspace(0, 1, 14), [0, .4, 1], [.016, .036, .044]), 'team', lambda X: U.w(Hips=1 - .6 * smooth(-X[:, 1], -1.0, -.8), **{'UpperLeg.R': .6 * smooth(-X[:, 1], -1.0, -.8)}), 130, up=lambda i, _: np.array([-1, .1, .2]), puff=.008, seed=k + 2, imp=1.6, mods=[('SUBSURF', dict(levels=1))])
# belt gear: amber lantern left, red ledger right behind the sash, bolts in a case at the back
q = on_trunk(M, [1.45], [1.0], .085)[0]; props.lantern(U, q - [0, .03, 0], 'Hips', s=.95, glow='amber', metal='brass'); mend(U, 'Lantern'); U.add('LanternHook', tube([q + [-.045, .025, 0], q + [-.01, .03, 0], q + [0, .0, 0]], .005, 6), 'brass', 'Hips', 30, g2=('drop',), g3=('drop',))
q = on_trunk(M, [-.62], [.945], .075)[0]; R = ry(-36) @ rx(4); props.ledger(U, q, R, 'Hips', (.135, .185, .046), cover='red'); U.add('LedgerStrap', tf(tube([(-.03, .09, 0), (-.03, .125, -.02), (.03, .125, -.02), (.03, .09, 0)], .006, 6, flat=.6), R, q), 'leather', 'Hips', 60, g2=('drop',), g3=('drop',))
props.tag(U, on_trunk(M, [.42], [1.20], .040)[0], rx(-6) @ ry(24), 'Torso', size=(.058, .085))
q = on_trunk(M, [2.75], [1.03], .070)[0]; R = rz(16) @ rx(6); U.add('Case', tf(join(loft([[(np.sin(t) * w, y, np.cos(t) * d) for t in np.linspace(0, 2 * np.pi, 18, endpoint=False)] for y, w, d in ((-.17, .034, .024), (-.165, .040, .030), (0, .048, .035), (.10, .056, .040), (.108, .060, .044), (.118, .060, .044), (.12, .050, .036), (.06, .045, .032))])), R, q), 'leather', 'Hips', 170, g3=('drop',))
U.add('Bolts', tf(join(*[m_ for i in range(7) for x, z in [((i - 3) * .012, .012 * (-1) ** i)] for m_ in (tube([(x, .05, z), (x * 1.3, .185, z)], .0042, 6), box((x * 1.25, .165, z), (.018, .040, .0022)))]), R, q), 'linen', 'Hips', 170, dens=.7, g2=('drop',), g3=('drop',))
# crossbow. Local frame: x across, y up, z forward; stock line through y = 1.215

def A(m):
    V = np.asarray(m[0], float); k = np.abs(V[:, 0]); V = np.stack([V[:, 0] * (1.1 + .21 * smooth(k, .05, .2)), V[:, 1] * 1.1, np.interp(V[:, 2], [-.155, .051, .722], [-.24, -.14, .74])], 1); return V @ PT.T + W0, m[1]
z = np.array([-.155, -.150, -.10, -.03, .04, .11, .20, .30, .42, .55, .625, .632]); hh = np.array([.028, .036, .040, .034, .024, .021, .024, .026, .023, .025, .022, .016]); hw = np.array([.014, .019, .021, .019, .017, .017, .018, .018, .017, .018, .018, .012]); cy = np.array([-.062, -.062, -.060, -.056, -.050, -.030, -.008, -.008, -.007, -.004, -.003, -.003]); t = np.linspace(0, 2 * np.pi, 20, endpoint=False); sq = lambda v: np.sign(v) * np.abs(v) ** .6
U.add('Stock', A(loft([np.stack([sq(np.sin(t)) * w, c_ + sq(np.cos(t)) * h, np.full(20, q)], 1) for q, h, w, c_ in zip(z, hh, hw, cy)])), 'wood', 'Weapon', 420, mods=[('SUBSURF', dict(levels=1))], imp=1.6, g3=('stock', 'prism', 4))
U.add('Inlay', A(join(*[box((s_ * .0205, y_, q), (.004, .018, .055)) for s_ in (-1, 1) for y_, q in ((-.058, -.09), (-.008, .40))], box((0, .0245, .43), (.013, .004, .34)))), 'brass', 'Weapon', 90, mods=[('BEVEL', dict(width=.0015, segments=1))], g2=('drop',), g3=('drop',))
s = np.linspace(-1, 1, 41); px, pz = s * .335, .600 - .135 * np.abs(s) ** 1.9; tip = np.abs(s) > .93; pz = pz + .035 * smooth(np.abs(s), .90, 1.0); w = np.interp(np.abs(s), [0, .5, .92, 1], [.021, .017, .010, .009]); d = np.interp(np.abs(s), [0, .5, .92, 1], [.011, .009, .006, .006]); T_ = nz(np.stack([np.gradient(px), 0 * s, np.gradient(pz)], 1)); N_ = np.stack([-T_[:, 2], 0 * s, T_[:, 0]], 1); e = np.linspace(0, 2 * np.pi, 12, endpoint=False)
U.add('Prod', A(loft([np.array([x, .010, q]) + np.outer(sq(np.sin(e)) * b, [0, 1, 0]) + np.outer(sq(np.cos(e)) * g, n_) for x, q, b, g, n_ in zip(px, pz, w, d, N_)])), 'steel', 'Weapon', 330, imp=2.6, g2=('prod', 'skin', 60) if False else None)
U.add('Binding', A(join(*[ring((0, .010, .600 - .012 + k * .004), 1, .0042, (0, 0, 1), 18, 6, (.030 + .002 * (k % 2), .036)) for k in range(7)], *[tube([(s_ * .022, .034, .565), (s_ * .034, .0, .60), (s_ * .022, -.026, .565)], .005, 6) for s_ in (-1, 1)])), 'linen', 'Weapon', 260, g2=('drop',), g3=('drop',))
n0 = np.array([0, .026, .175]); st = [np.array([k * .327, .012, pz[0] - .004]) for k in (-1, 1)]
U.add('String', A(join(tube([st[0], st[0] * .5 + n0 * .5 + [0, .001, 0], n0 + [-.006, 0, 0], n0, n0 + [.006, 0, 0], st[1] * .5 + n0 * .5 + [0, .001, 0], st[1]], .0036, 7), tube([n0 + [-.05, -.001, .008], n0, n0 + [.05, -.001, .008]], .0052, 7))), 'linen', 'Weapon', 130, dens=.6, imp=2.0, g2=('drop',), g3=('drop',))
U.add('Lock', A(join(tf(lathe([(.0, -.011), (.017, -.011), (.018, 0), (.017, .011), (.0, .011)], 18), rz(90), (0, .018, .173)), box((0, .024, .212), (.012, .007, .055)), tube(bez([(0, -.030, .190), (0, -.060, .16), (0, -.082, .10), (0, -.100, .03)], 14), .0048, 7), box((0, -.016, .175), (.044, .022, .034)))), 'iron', 'Weapon', 190, g2=('drop',), g3=('drop',))
U.add('Stirrup', A(tube(bez([(-.018, 0, .625), (-.042, 0, .650), (-.040, 0, .700), (0, 0, .722), (.040, 0, .700), (.042, 0, .650), (.018, 0, .625)], 24), .0062, 7)), 'blackiron', 'Weapon', 150, g3=('drop',))
U.add('BoltShaft', A(join(tube([(0, .032, .185), (0, .032, .235)], .0055, 7), tube([(0, .032, .335), (0, .032, .640)], .0055, 7))), 'pale' if 'pale' in mats.SPEC else 'wood', 'Weapon', 40, g2=('drop',), g3=('drop',)); U.add('BoltHead', A(tf(blade([(0, .006), (.012, .011), (.05, .0008)], .006), rx(90), (0, .032, .636))), 'steel', 'Weapon', 30, g2=('drop',), g3=('drop',)); U.add('Vanes', A(join(*[box((s_ * .012, .034, .210), (.018, .0018, .045)) for s_ in (-1, 1)])), 'red', 'Weapon', 30, g2=('drop',), g3=('drop',))
if __name__ == '__main__':
    out = sys.argv[1] if len(sys.argv) > 1 else '/tmp/cc/out/crossbow-auditors'; U.build(out); held(out + '/crossbow-auditors_lod0.glb', 'Auditor_Idle', ['Auditor_Cheer', 'Auditor_Hit', 'Auditor_Die'])
