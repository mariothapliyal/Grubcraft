"""Debt Collectors: living riders of the Concord. Wide black hat with a debt note, double-breasted black greatcoat, team scarf, hooked
lance with a team pennon, on a skeletal horse in green-bronze face armour and a black caparison with team strips."""
from horse import *
import horse
U = U3('Debt Collectors', 'concord/debt-collectors/debt-collectors.glb', budget=(25800, 10000, 3000, 640)); U.clip = 'Cav_Idle'; r = U.rig
M = Folk(U, 'd', dict(asian=.0, age=.80, muscle=.55, weight=.55, mods={'head/head-rectangular': .6, 'nose/nose-hump-incr': .5, 'cheek/l-cheek-bones-incr': .5, 'cheek/r-cheek-bones-incr': .5}), 'middleage_caucasian_male/middleage_lightskinned_male_diffuse.png', (.86, .74, .66))
W0 = np.array([-.2, 1.12, .3]); D = nz([.18, .18, .95]); RN = np.array([.0, 1.255, .47]); M.grip('R', 'Weapon', W0, D, 'Cav_Idle'); M.grip('L', 'H_Spine1', RN, nz([-.25, .35, 1]), 'Cav_Idle')
M.head(stubble=.7); M.hair(top=1.735, back=.105, off=.014); M.beard(wide=.055, low=.165, up=.080, off=.018); M.tache(w=.040, r=.0075, curl=.004)
for s in 'LR':
    M.hand(s); M.forearm(s); M.sleeve(s, 'wool', x1=.560, r0=.092, r1=.066, cuffmat='leather')
M.shirt('wool', low=.92, neck=1.505, arm=.185, fold=.006); skirts(U, M, 1.045, .45, .150, slit=(.12, .20), legs=1.0, g3=('skirts', 'hull', 24))
M.trousers('wool_grey', y1=.40, rk=.090, r1=.064); M.boots('leather_dark', r=.076, top=.47)
for p in U.parts:       # this rig leaves the Foot joints on the ground: the boots ride with the shins
    for s in 'LR':
        if p['name'] in ('Boot' + s, 'Sole' + s, 'BootCuff' + s): p['bone'] = 'LowerLeg.' + s
for s in 'LR':          # stirrups and spurs, on the boots
    x = .1215 * (1 if s == 'L' else -1); U.add('Stirrup' + s, join(tube(bez([(x - .056, -.006, .105), (x - .058, .06, .105), (x, .150, .105), (x + .058, .06, .105), (x + .056, -.006, .105)], 22), .0062, 7), box((x, -.010, .105), (.122, .010, .046))), 'blackiron', 'LowerLeg.' + s, 130, g2=('drop',), g3=('drop',)); U.add('Spur' + s, join(tube(bez([(x - .040, .075, .02), (x - .036, .075, -.05), (x, .078, -.075), (x + .036, .075, -.05), (x + .040, .075, .02)], 16), .0052, 6), tube([(x, .078, -.072), (x, .084, -.105)], .005, 6), tf(lathe([(0, -.003), (.017, -.002), (.017, .002), (0, .003)], 8), rz(90), (x, .084, -.112))), 'brass', 'LowerLeg.' + s, 90, g2=('drop',), g3=('drop',))
M.ring('Belt', (1.052, 1.008, 5), lambda a, t: .028 + .014 * np.sin(np.pi * np.clip(t, 0, 1)) ** .35, 'leather', 'Hips', 240, mods=[('SOLIDIFY', dict(thickness=.006, offset=-1))], g3=('drop',))
buckle(U, 'Buckle', (0, 1.030, float(on_trunk(M, [0.], [1.03], .045)[0, 2])), rx(0), 'Hips', (.064, .056)); tw = M.wt(M.m.arm < .5)
# double-breasted front
for s in (-1, 1):
    p = on_trunk(M, np.full(24, s * .30) * np.interp(np.linspace(0, 1, 24), [0, 1], [1.1, .8]), np.linspace(1.43, 1.06, 24), .027); band(U, f'Facing{s}', p, .010, 'velvet', tw, 60, up=lambda i, q, s=s: np.array([.3 * s, .1, 1]), g2=('drop',), g3=('drop',))
U.add('Buttons', join(*[ball(q, .0125, 10, 6, (1, 1, .7)) for s in (-1, 1) for q in on_trunk(M, np.linspace(.27, .20, 6) * s, np.linspace(1.40, 1.10, 6), .036)]), 'brass', tw, 230, g2=('drop',), g3=('drop',))
# high collar and wound team scarf, tail thrown back
a = np.linspace(.42, 2 * np.pi - .42, 60); G = np.array([np.stack([np.sin(a) * q, np.full(60, y) - .012 * np.cos(a), .030 + np.cos(a) * q * .98], 1) for y, q in ((1.462, .112), (1.50, .100), (1.545, .102), (1.585, .112), (1.600, .118))]); V, F = grid(G); U.add('Collar', (V, up(F, V, (0, 0, -1), 2 * 59 + 30)), 'wool', 'Neck', 260, sheet=True, th=.008, mods=[('SUBSURF', dict(levels=1))], g3=('drop',))
a = np.linspace(0, 4 * np.pi, 80); q = np.stack([np.sin(a) * (.112 + .006 * np.sin(a * 2.3)), 1.478 + .036 * a / (4 * np.pi) + .010 * np.sin(a * 1.5) - .014 * np.cos(a), .038 + np.cos(a) * (.112 + .006 * np.sin(a * 1.7))], 1); V, F = tube(q, .027 + .004 * np.sin(a * 5.1), 14); V = cloth.puff(V, .006, 40, 2); U.add('Scarf', (V, F), 'team', 'Neck', 520, imp=1.7, g3=('scarf', 'hull', 14))
for k, (x, L) in enumerate(((.075, .50), (.105, .38))): q = bez([(x, 1.50, -.050), (x + .02, 1.45, -.14), (x + .03 + .02 * k, 1.36, -.14 - L * .45), (x + .05, 1.33, -.14 - L * .75), (x + .04, 1.27 + .03 * k, -.14 - L)], 26); band(U, f'ScarfTail{k}', q, np.interp(np.linspace(0, 1, 26), [0, .2, 1], [.022, .044, .052]), 'team', 'Chest', 200, up=lambda i, _: nz(np.array([.55, 1, -.1])), puff=.010, seed=k + 5, imp=1.7, mods=[('SUBSURF', dict(levels=1))], th=.006)
T = rx(-5) @ rz(-4); at = felt_hat(U, [(.002, .152), (.045, .156), (.078, .150), (.096, .132), (.100, .10), (.103, .04), (.1045, .010), (.118, -.002), (.17, -.006), (.225, -.002), (.268, .008), (.282, .016)], np.array([0, 1.722, .048]), T, wob=(.022, .009), brim=.12); hat_band(U, at, [(.101, .050), (.107, .045), (.110, .028), (.110, .012), (.104, .006)], 'velvet'); props.tag(U, at([[.035, .070, .122]])[0], T @ rx(-12) @ ry(14) @ rz(-8), 'Head', size=(.055, .082), name='HatNote', ribbon=False)
c = on_trunk(M, [-1.30], [.955], .075)[0]; props.ledger(U, c, ry(-75) @ rx(6), 'Hips', (.115, .155, .040), cover='red'); c = on_trunk(M, [1.25], [1.0], .055)[0]
U.add('Keys', join(ring(c - [0, .03, 0], .030, .0038, (1, 0, .2), 20, 6), *[tf(join(tube([(0, 0, 0), (0, -.075, 0)], .0038, 6), ring((0, .010, 0), .011, .003, (0, 0, 1), 12, 5), box((.010, -.066, 0), (.018, .008, .004)), box((.008, -.052, 0), (.014, .006, .004))), ry(90) @ rz(a_), c + [0, -.066, a_ * .0007]) for a_ in (-22, 4, 26)]), 'brass', 'Hips', 260, g2=('drop',), g3=('drop',))
# ---- horse
bones(U); reins = head(U); tail(U); caparison(U); saddle(U)
B0 = r.pose('Cav_Idle', 0) @ r.ibm
# reins: from the bit, sagging past the neck, through the left fist and down over the saddle bow; laid out in the seat, then unposed
for k, (p, s) in enumerate(zip(reins, (-1, 1))):
    p = (B0[r.i['H_Head']] @ np.r_[p, 1])[:3]; h = RN + [s * .006, 0, 0]; q = bez([p, p * .62 + h * .38 + [s * .085, -.07, 0], p * .25 + h * .75 + [s * .055, -.05, 0], h + [0, -.020, .05], h, h + [0, -.05, -.055], h + [s * .015, -.16, -.03], h + [s * .02, -.21, .03]], 44)
    def w(X, q=q): t = np.array([np.argmin(((q - x) ** 2).sum(1)) for x in X]) / 43; f = smooth(t, .03, .50); return U.w(**{'H_Head': 1 - f, 'Wrist.L': f})
    V, F = tube(q, .0068, 6, flat=.45); W = w(V); V = (np.linalg.inv(np.einsum('nj,jab->nab', W, B0)) @ np.c_[V, np.ones(len(V))][:, :, None])[:, :3, 0]
    def w2(X, V=V, W=W): return W[cKDTree(V).query(X)[1]]
    U.add(f'Rein{k}', (V, F), 'leather', w2, 170, imp=1.2, g2=('drop',), g3=('drop',))
wc = cloth_w(U)
z = -.36; c = horse.on_cloth(-.40, .60, -1, .055); R = ry(-90); U.add('Bag', tf(box((0, 0, 0), (.25, .21, .085)), R, c), 'leather', wc, 150, mods=[('BEVEL', dict(width=.018, segments=3))], g3=('drop',)); U.add('BagFlap', tf(join(box((0, .045, .046), (.256, .125, .010)), *[box((q, .0, .054), (.022, .15, .006)) for q in (-.07, .07)]), R, c), 'leather_dark', wc, 90, mods=[('BEVEL', dict(width=.004, segments=1))], g2=('drop',), g3=('drop',)); U.add('BagBuckles', tf(join(*[box((q, -.030, .060), (.030, .024, .006)) for q in (-.07, .07)]), R, c), 'brass', wc, 40, g2=('drop',), g3=('drop',)); props.tag(U, c + [-.075, -.005, .02], ry(-90), wc, size=(.10, .15), name='SaddleNote')
c = horse.on_cloth(-.38, .50, 1, .075); props.lantern(U, c, wc, s=1.25, glow='mint', metal='brass'); mend(U, 'Lantern'); U.add('LanternArm', tube([c + [-.075, .055, 0], c + [-.02, .062, 0], c + [0, .046, 0], c + [0, .03, 0]], .007, 7), 'blackiron', wc, 50, g2=('drop',), g3=('drop',))
# ---- collection lance along D from the right hand: ash shaft, steel spear with a purse hook, team pennon, cord
R = np.stack([nz(np.cross([0, 1., 0], D)), nz(np.cross(D, np.cross([0, 1., 0], D))), D], 1); A = lambda m: tf(m, R, W0)
U.add('Shaft', A(tube([(0, 0, q) for q in np.linspace(-.90, 1.54, 14)], np.interp(np.linspace(-.9, 1.54, 14), [-.9, 0, 1.54], [.0215, .0195, .0165]), 12)), 'wood', 'Weapon', 260, imp=2.4, g2=('Shaft', 'prism', 5), g3=('Shaft', 'prism', 3)); U.add('Butt', A(tf(lathe([(0, -.075), (.010, -.06), (.023, -.01), (.025, .05), (.021, .055)], 12), rx(90) @ np.diag([1, -1., 1]) @ np.diag([1., -1, 1]), (0, 0, -.90))), 'blackiron', 'Weapon', 60, g2=('drop',), g3=('drop',))
U.add('Grip', A(tube([(0, 0, q) for q in np.linspace(-.12, .14, 40)], .0225 + .0015 * np.sin(np.arange(40) * 1.6), 10)), 'leather', 'Weapon', 160, g2=('drop',), g3=('drop',)); U.add('Socket', A(tube([(0, 0, 1.44), (0, 0, 1.46), (0, 0, 1.60), (0, 0, 1.62), (0, 0, 1.66)], [.021, .024, .020, .026, .014], 12)), 'brass', 'Weapon', 100, g3=('drop',))
U.add('LanceHead', A(tf(blade([(0, .012), (.04, .030), (.10, .042), (.20, .036), (.32, .018), (.40, .0012)], .013), rx(90) , (0, 0, 1.64))), 'steel', 'Weapon', 110, imp=2.6)
U.add('Hook', A(tube(bez([(0, -.012, 1.57), (0, -.075, 1.60), (0, -.135, 1.68), (0, -.125, 1.79), (0, -.070, 1.815), (0, -.045, 1.775)], 30), np.interp(np.linspace(0, 1, 30), [0, .5, 1], [.013, .011, .002]), 9, flat=.7)), 'steel', 'Weapon', 190, imp=2.0, g3=('drop',))
x = np.linspace(0, 1, 26); y = np.linspace(-.5, .5, 9); G = np.array([[(.045 * np.sin(6.5 * t + .5 + e) * t ** .7 + .012, -.022 - .52 * t * (1 - (0 if abs(e) > .3 else .0)) + (.10 * (.5 - abs(e)) * 2 * (t ** 6)), 1.40 - .16 * t * 1.2 + e * .19 * (1 - .45 * t)) for e in y] for t in x]); V, F = grid(G); V = np.asarray(V); U.add('Pennon', A((V[:, [0, 1, 2]], F)), 'team', 'Weapon', 330, sheet=True, th=.004, imp=2.0, dens=1.1)
a = np.linspace(0, 2 * np.pi * 6, 90); U.add('Cord', A(tube(np.stack([np.cos(a) * .026, np.sin(a) * .026, .55 + a * .0022], 1), .0068, 6)), 'linen', 'Weapon', 300, g2=('drop',), g3=('drop',))
if __name__ == '__main__':
    out = sys.argv[1] if len(sys.argv) > 1 else '/tmp/cc/out/debt-collectors'; U.build(out); p = out + '/debt-collectors_lod0.glb'; rider(p, 'Cav_Idle', ('Cav_Attack2', 'Cav_Cheer'))
