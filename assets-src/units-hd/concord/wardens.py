"""Gravewardens: skeletons in black plate that guard the Concord's graves. Great helm with a verdigris brow and nasal, team
horsehair crest, green-bronze cops, team tabards, a coffin-lid shield under lock and key, a long flanged brass mace."""
from folk import *
import skeleton as S
mats.SPEC['plate'] = dict(mats.SPEC['blackiron'], base='#3b3e45', dark='#24262b', edge='#a9a8a2', edged=.95, rough=.40, rvar=.35, slum=1.3, bump=.35, grime=('#4a3020', .55))
U = U2('Gravewardens', 'concord/gravewardens/gravewardens.glb'); r = U.rig; P = r.P
M_ = Folk(U, 'w', dict(asian=.0, age=.6, muscle=.75, weight=.5, mods={}), 'middleage_caucasian_male/middleage_lightskinned_male_diffuse.png')
SD = nz(np.array([0, .894, .447])); SP, SH = np.array([-.22, .985, .213]), np.array([.15, 1.02, .245])
hold = {'R': S.grip(r, 'R', 'Weapon', SP, SD, 'Wardens_Idle'), 'L': S.grip(r, 'L', 'Shield', SH, [-1, 0, 0], 'Wardens_Idle')}
for q in S.pieces(r, hold, legs=False, ribs=False):
    n = q['name']; V, F, low = q['V'], q['F'], None
    if n[0] in 'PHF' and n.startswith(('Pelvis', 'Humerus')) or 'lumbar' in n or 'horacic' in n or n in ('Skull', 'Jaw') or 'Teeth' in n: continue      # nothing of the skull shows but the light in the sights
    hand = 'Hand' in n; U.add(n, (V, F), 'teeth' if 'Teeth' in n else 'bone', q['bone'], int(q['tri'] * (.45 if n in ('Skull', 'Jaw') or 'Teeth' in n else 1)), g2=q['g2'] if hand else ('drop',), g3=q['g3'] if hand else ('drop',), dens=1.2 if hand else .6, imp=1, low=low)
bev = lambda w=.002, s=1: ('BEVEL', dict(width=w, segments=s, limit_method='ANGLE')); sol = lambda t: ('SOLIDIFY', dict(thickness=t, offset=-1)); sub = lambda n=1: ('SUBSURF', dict(levels=n))
# ---- great helm: straight sides, flat-topped skull, two sights cut right through
hc = np.array([0, 0, .046]); n = 220; a = np.linspace(-np.pi, np.pi, n, endpoint=False); front = np.maximum(np.cos(a), 0)
prof = [(1.492, .108, .124), (1.496, .1135, .1295), (1.53, .1135, .131), (1.60, .114, .134), (1.655, .1145, .136), (1.70, .115, .136), (1.735, .115, .135), (1.775, .113, .132), (1.80, .107, .124), (1.825, .092, .107), (1.842, .066, .077), (1.850, .034, .040), (1.852, .001, .001)]
ys = np.unique(np.r_[np.linspace(1.492, 1.80, 78), np.linspace(1.80, 1.852, 18)]); pr = np.array(prof); X = np.interp(ys, pr[:, 0], pr[:, 1]); Z = np.interp(ys, pr[:, 0], pr[:, 2]); X, Z = (ndi.gaussian_filter1d(q, 1.6, mode='nearest') for q in (X, Z)); X[-1] = Z[-1] = .001
keel = .012 * front ** 14
G = np.stack([np.stack([np.sin(a) * x, np.full(n, y - .030 * front ** 6 * np.interp(y, [1.492, 1.6], [1, 0])), np.cos(a) * (z + keel * np.interp(y, [1.45, 1.8], [1, .2]))], 1) for y, x, z in zip(ys, X, Z)]) + hc; V, F = grid(G, True); V, F = axial(V, F)
aa_, yy = np.tile(a, len(ys)), np.repeat(ys, n)
def slit(q): q = list(q); m = np.angle(np.exp(1j * aa_[q]).mean()); y = yy[q].mean(); return .13 < abs(m) < .86 and abs(y - 1.672) < .0095
U.add('Helm', (V, [q for q in F if not slit(q)]), 'plate', 'Head', 1500, mods=[sol(.006)], dens=1.6, imp=1.8, g2=('helm', 'hull', 110), g3=('helm', 'hull', 40))
at = lambda A, y, d: np.stack([np.sin(A) * (np.interp(y, ys, X) + d), np.broadcast_to(y, np.shape(A)), hc[2] + np.cos(A) * (np.interp(y, ys, Z) + d + .012 * np.maximum(np.cos(A), 0) ** 14 * np.interp(y, [1.45, 1.8], [1, .2]))], -1)
b = np.linspace(-np.pi, np.pi, 72, endpoint=False); V, F = grid(np.array([at(b, y, d) for y, d in ((1.744, -.002), (1.742, .006), (1.736, .008), (1.704, .008), (1.698, .006), (1.696, -.002))]), True); U.add('Brow', axial(V, F), 'verdigris', 'Head', 360, dens=1.2, g2=('helm', 'hull', 110), g3=('helm', 'hull', 40))
rows = [at(np.linspace(-1, 1, 7) * w / .13, y, .008 + .003 * np.cos(np.linspace(-1, 1, 7) * 1.5)) for y, w in zip(np.linspace(1.715, 1.462, 16), np.interp(np.linspace(0, 1, 16), [0, .2, .6, 1], [.017, .013, .017, .024]))]; V, F = grid(np.array(rows)); V[:, 1] = V[:, 1]; U.add('Nasal', outward(V, F, (0, 1.6, 0)), 'verdigris', 'Head', 160, mods=[sol(.010), bev()], dens=1.2, imp=1.6, g2=('helm', 'hull', 110), g3=('helm', 'hull', 40))
V, F = grid(np.array([at(b, y, d) - np.array([0, .030, 0]) * (np.maximum(np.cos(b), 0) ** 6)[:, None] for y, d in ((1.514, .000), (1.512, .006), (1.494, .008), (1.488, .004), (1.488, -.006))]), True); U.add('HelmRim', axial(V, F), 'verdigris', 'Head', 260, g2=('drop',), g3=('drop',))
U.add('HelmRivets', join(*[ball(at(np.array([t]), 1.720, .009)[0], .0062, 8, 6) for t in np.linspace(-np.pi, np.pi, 18, endpoint=False) if abs(t) > .15]), 'brass', 'Head', 300, dens=.8, g2=('drop',), g3=('drop',))
for s in (-1, 1): U.add(f'Eye{s}', tf(ball((0, 0, 0), 1, 12, 8, (.017, .0085, .006)), ry(22 * s), at(np.array([.40 * s]), 1.672, -.010)[0]), 'mint', 'Head', 60, dens=.6, imp=1, g2=('drop',), g3=('drop',))
b_ = np.linspace(-1.1, 1.1, 24); V, F = grid(np.array([at(b_, y, -.0135) for y in np.linspace(1.70, 1.52, 5)])); U.add('Breaths', join(*[box(at(np.array([q]), y, .0005)[0], (.0062, .034, .003), ry(np.degrees(q))) for q in np.r_[np.linspace(.24, .74, 6), -np.linspace(.24, .74, 6)] for y in (1.560, 1.608)]), 'void', 'Head', 300, dens=.2, g2=('drop',), g3=('drop',)); U.add('Dark', outward(V, F, (0, 1.6, 0)), 'void', 'Head', 90, dens=.15, g2=('drop',), g3=('drop',))
# crest: a roached horsehair brush in the team colour on a bronze comb
t = np.linspace(0, 1, 60); path = bez([(0, 1.792, .165), (0, 1.846, .105), (0, 1.862, .030), (0, 1.842, -.050), (0, 1.772, -.100), (0, 1.665, -.118)], 60); T = nz(np.gradient(path, axis=0)); up = nz(np.cross(T, [1, 0, 0])); up = up if up[25][1] > 0 else -up; hgt = np.interp(t, [0, .08, .35, .7, 1], [.050, .095, .135, .130, .085]); rows = []
for i in range(60):
    e = 1 + .10 * np.sin(i * 2.7) + .08 * np.sin(i * 1.3 + 1); h = hgt[i] * e; w = .017; lean = -T[i] * .0 + T[i] * .22; rows.append([path[i] + up[i] * y * h + lean * y * y * h + np.array([sx * ww, 0, 0]) for y, ww, sx in ((-.05, w * .8, 1), (.35, w * 1.15, 1), (.75, w * 1.0, 1), (.97, w * .45, 1), (1.0, 0, 1), (.97, w * .45, -1), (.75, w * 1.0, -1), (.35, w * 1.15, -1), (-.05, w * .8, -1))])
V, F = loft(np.array(rows)); V, F, _ = modded(V, F, [sub(2)]); s_ = cKDTree(path).query(V)[1]; V = V + np.array([1, 0, 0]) * (np.sign(V[:, 0]) * .0032 * fbm(np.stack([s_ * .9, V[:, 1] * 4, V[:, 0] * 0], 1), 1, 2, 3))[:, None]; U.add('Crest', (V, F), 'team', 'Head', 620, dens=1.3, imp=2.4, g3=('crest', 'hull', 16))
U.add('CrestComb', tube(path + up * .002, .0125, 8, flat=1.6), 'verdigris', 'Head', 150, g2=('drop',), g3=('drop',))
# ---- cuirass beaten over the trunk, with a keel and three bronze bands
chest = lambda X: (lambda k: U.w(Torso=1 - k, Chest=k))(smooth(X[:, 1], 1.33, 1.43))
v, f = M_.shirt('plate', off=.030, low=1.03, neck=1.492, arm=.165, fold=0, relax=60, name='Cuirass', tri=1100, imp=1.3); p = U.parts[-1]
k = smooth(p['V'][:, 2], .05, .14) * np.exp(-(p['V'][:, 0] / .035) ** 2) * smooth(-p['V'][:, 1], -1.42, -1.30); p['V'] = p['V'] + np.array([0, 0, .016]) * k[:, None]; p['bone'] = chest; p['single'] = False; CV, CF = p['V'], np.asarray(p['F'])
from mathutils.bvhtree import BVHTree; from mathutils import Vector; ct = BVHTree.FromPolygons(CV.tolist(), CF.tolist())
def around(y, d, n=96, zc=.035, th=None):
    th = np.linspace(-np.pi, np.pi, n, endpoint=False) if th is None else th; out = []
    for q in th: dr = Vector((np.sin(q), 0, np.cos(q))); h = ct.ray_cast(Vector((0, y, zc)) + dr * .6, -dr); out.append(np.array(h[0]) + np.array(dr) * d if h[0] else np.array([np.sin(q) * (.16 + d), y, zc + np.cos(q) * (.13 + d)]))
    return np.array(out)
for i, y in enumerate((1.245, 1.155, 1.075)):
    V, F = grid(np.array([around(y + dy, d) for dy, d in ((.013, -.004), (.011, .005), (.004, .008), (-.006, .008), (-.012, .005), (-.013, -.004))]), True); U.add(f'Band{i}', axial(V, F), 'verdigris', chest, 330, dens=.9, g2=('drop',), g3=('drop',))
    U.add(f'BandRiv{i}', join(*[ball(q, .0058, 6, 5) for q in around(y, .009, th=np.linspace(-1.5, 1.5, 9))]), 'brass', chest, 130, dens=.6, g2=('drop',), g3=('drop',))
t = np.linspace(0, 2 * np.pi, 60, endpoint=False); g = np.array([np.stack([np.sin(t) * rx_, y - .030 * np.maximum(np.cos(t), 0) ** 2 * k, np.cos(t) * rz_ + .030], 1) for y, rx_, rz_, k in ((1.545, .082, .084, 0), (1.52, .086, .088, 0), (1.500, .100, .100, .3), (1.480, .135, .122, .7), (1.462, .160, .138, 1), (1.452, .166, .142, 1.1))]); V, F = grid(g, True); U.add('Gorget', axial(V, F), 'plate', 'Chest', 420, mods=[sol(.006), sub()], g2=('gorget', 'hull', 24), g3=('drop',)); U.add('GorgetEdge', tube(np.vstack([g[-1], g[-1][:1]]), .0062, 7, (False, False)), 'verdigris', 'Chest', 220, g2=('drop',), g3=('drop',))
# ---- fauld: four hoops that slide over each other, belt, keys and lock
hipw = lambda X: (lambda k, l: U.w(Hips=1 - k, **{'UpperLeg.L': k * l, 'UpperLeg.R': k * (1 - l)}))(smooth(-X[:, 1], -.93, -.72) * .55, smooth(X[:, 0], -.09, .09))
for i in range(4):
    y = 1.055 - .062 * i; b0 = .034 + .017 * i; V, F = M_.ring(f'Hoop{i}', (y, y - .078, 7), lambda q, u, b0=b0: b0 + .012 * u + .006 * (u > .9) + .008 * np.maximum(np.cos(q), 0) ** 10, 'plate', hipw if i else 'Hips', 380, mods=[sol(.005)], g2=('Fauld', 'hull', 90), g3=('Fauld', 'hull', 22), n=88)
    e = np.array(V).reshape(7, 88, 3)[-1]; U.add(f'HoopEdge{i}', tube(np.vstack([e, e[:1]]), .0048, 6, (False, False)), 'verdigris', hipw, 190, dens=.7, g2=('drop',), g3=('drop',))
M_.ring('Belt', (1.075, 1.030, 6), lambda q, u: .034 + .016 * np.sin(np.pi * u) ** .4, 'leather_dark', 'Hips', 200, g2=('drop',), g3=('drop',)); zf = .035 + float(M_.m.trunkR(np.array([0.]), np.array([1.05]))[0]) + .054; buckle(U, 'Buckle', (0, 1.052, zf), rx(0), 'Hips', (.066, .056))
kx = np.array([.150, 1.035, .140]); U.add('KeyRing', join(ring(kx + [0, -.03, 0], .030, .003, (.4, 0, 1), 20, 6), *[tf(join(tube([(0, -.03, 0), (0, -.115 - .012 * i, 0)], .0042, 6), ring((0, -.016, 0), .014, .0036, (0, 0, 1), 12, 5), box((.012, -.105 - .012 * i, 0), (.022, .009, .005)), box((.010, -.088 - .012 * i, 0), (.016, .007, .005))), rz(-14 + 14 * i), kx + [0, -.045, .003 * i]) for i in range(3)]), 'brass', 'Hips', 330, g2=('drop',), g3=('drop',))
# ---- team tabards, front and back, hung and torn
for nm, sg, ln, hw in (('TabardF', 1, .50, .115), ('TabardB', -1, .46, .135)):
    nx, ny = 34, 56; zt = .035 + sg * (float(M_.m.trunkR(np.array([0. if sg > 0 else np.pi]), np.array([1.03]))[0]) + .060); Q = np.array([[(e * hw * (1 + .28 * v), 1.036 - ln * v, zt + sg * (.030 * v ** .5 + .050 * v + .016 * np.sin(e * 5.0 + .6 * sg) * v ** .7 + .006 * np.sin(e * 11) * v) - sg * .05 * e * e) for e in np.linspace(-1, 1, nx)] for v in np.linspace(0, 1, ny)]); V, F = grid(Q); tv, ux = np.repeat(np.linspace(0, 1, ny), nx), np.tile(np.linspace(0, 1, nx), ny); V, F, tv, ux = cloth.refine(V, ny, nx, 3); V = cloth.puff(V, .007, 11, 3 + sg); V, F, ix = cloth.tear(V, F, tv, 5 + sg, .20, 9, .02, ux); V, F = outward(V, F, (0, .9, .035)); U.add(nm, (V, F), 'team', lambda X: (lambda k, l: U.w(Hips=1 - k, **{'UpperLeg.L': k * l, 'UpperLeg.R': k * (1 - l)}))(smooth(-X[:, 1], -.98, -.62) * .85, smooth(X[:, 0], -.09, .09)), 620, sheet=True, th=.007, dens=1.2, imp=2.0)
    if sg > 0:      # brass lock badge sewn on the cloth
        props.padlock(U, (0, .86, zt + .085), rx(-6), lambda X: U.w(Hips=np.full(len(X), .7), **{'UpperLeg.L': np.full(len(X), .15), 'UpperLeg.R': np.full(len(X), .15)}), s=1.5, name='TabLock')
U.add('Breech', ball((0, .925, .036), 1, 28, 18, (.158, .120, .108)), 'plate', 'Hips', 170, dens=.5, g2=('Breech', 'hull', 20), g3=('Breech', 'hull', 10))      # closes the hollow under the hoops
# ---- arms
def seg_plate(name, A, B, rad, mat, bone, tri=220, nn=22, flat=1.0, hint=(0, 0, 1), mods=(), **k):
    A, B = np.asarray(A, float), np.asarray(B, float); t = np.array([q[0] for q in rad]); U.add(name, tube(A + (B - A) * t[:, None], [q[1] for q in rad], nn, flat=flat, hint=hint), mat, bone, tri, mods=list(mods), **k)
def cop(name, c, out, bones, s=1.0, tri=300, fan=False):
    """elbow or knee cop: a ridged bronze cup with a scalloped fan on the outer side"""
    c = np.asarray(c, float); V, F = ball((0, 0, 0), .062 * s, 28, 20, (1, 1.05, .92)); w = lambda X, b=bones: U.w(**{b[0]: np.full(len(X), .5), b[1]: np.full(len(X), .5)}); V = V * (1 + .05 * np.exp(-(V[:, 1:2] / (.010 * s)) ** 2)); V, F = V + c, F; U.add(name, (V, F), 'verdigris', w, tri, dens=1.0, g3=(name, 'hull', 10))
    if fan:
        R = frame((0, 1, 0), out); a_ = np.linspace(0, 2 * np.pi, 36, endpoint=False); sc = .060 * s * (1 + .14 * np.abs(np.cos(a_ * 2.5))); L = [np.stack([np.cos(a_) * sc * k, np.sin(a_) * sc * k * 1.05, np.full(36, z)], 1) for k, z in ((.45, .062 * s), (.75, .066 * s), (1.0, .056 * s))]; V, F = grid(np.array(L), True); V2, F2 = grid(np.array([L[0] * [0, 0, 1], L[0]]), True); m = join((V, F), (V2, F2)); V, F = m; o = np.asarray(out, float); xa = nz(np.cross([0, 1, 0], o)) if abs(o[1]) < .9 else np.array([1., 0, 0]); B = np.stack([xa, np.cross(o, xa), o], 1); V = V @ B.T + c; V, F = outward(V, F, c - o * .2); U.add(name + 'Fan', (V, F), 'verdigris', w, 200, mods=[sol(.005)], g2=('drop',), g3=('drop',))
for s in 'LR':
    sx = 1 if s == 'L' else -1; J, E = P['UpperArm.' + s], P['LowerArm.' + s]; Wr, Fh, Fa = hold[s]; ax = np.array([sx, 0, 0.])
    dome = ball((0, 0, 0), 1, 36, 26); V = dome[0] * [.098, .100, .104]; V = V * (1 + .035 * np.exp(-((V[:, 2:3]) / .012) ** 2)); half = lambda X, s=s: U.w(**{'Shoulder.' + s: np.full(len(X), .55), 'UpperArm.' + s: np.full(len(X), .45)})
    U.add('Pauldron' + s, (V + J + [sx * .012, .004, 0], dome[1]), 'verdigris', half, 460, dens=1.1, imp=1.4, g3=('Pauldron' + s, 'hull', 16))
    U.add('PauldronBoss' + s, (lambda m: (m[0] + J + [sx * .012, .104, 0], m[1]))(tf(lathe([(.026, -.004), (.026, .003), (.014, .010), (.0, .013)], 16))), 'brass', half, 70, g2=('drop',), g3=('drop',))
    for i, (x0, r0) in enumerate(((.055, .094), (.085, .086), (.113, .078))): U.add(f'Lame{i}{s}', tf(lathe([(r0 - .022, 0), (r0, .001), (r0 + .002, .016), (r0 - .006, .040), (r0 - .030, .040)], 34), rz(90 * sx), J + ax * (x0 + .040)), 'plate', 'UpperArm.' + s, 200, mods=[sol(.003)] if False else [], sheet=False, g2=(f'Lame{s}', 'hull', 24), g3=(f'Lame{s}', 'hull', 12)); mend_last = None
    seg_plate('Rerebrace' + s, J + ax * .04, E, [(0, .052), (.02, .056), (.6, .054), (.97, .048), (1, .044)], 'plate', 'UpperArm.' + s, 170, g2=('drop',), g3=('drop',))
    cop('Elbow' + s, E, np.array([0, 0, -1.]), ('UpperArm.' + s, 'LowerArm.' + s), .92)
    seg_plate('Vambrace' + s, E, Fa, [(0, .040), (.12, .047), (.4, .053), (.72, .046), (.76, .050), (.80, .052), (.97, .064), (1.0, .066), (1.0, .060), (.9, .040)], 'plate', 'LowerArm.' + s, 330, g3=('Vam' + s, 'prism', 4)); e_ = E + (Fa - E) * .985; U.add('VamEdge' + s, ring(e_, .0655, .0048, Fa - E, 26, 6), 'verdigris', 'LowerArm.' + s, 130, g2=('drop',), g3=('drop',))
    # ---- legs
    Hp, Kn, An = np.array([sx * .098, .93, .040]), np.array([sx * .120, .525, .052]), np.array([sx * .121, .10, .018])
    lw = lambda X, s=s: (lambda k: U.w(Hips=k, **{'UpperLeg.' + s: 1 - k}))(smooth(X[:, 1], .84, .95) * .5)
    seg_plate('Cuisse' + s, Hp, Kn, [(0, .088), (.1, .096), (.45, .090), (.8, .073), (.93, .070), (.955, .076), (1, .070)], 'plate', lw, 300, 28, g3=('Cui' + s, 'prism', 4), imp=1.2)
    cop('Knee' + s, Kn + [0, .004, .014], np.array([sx * 1., 0, 0]), ('UpperLeg.' + s, 'LowerLeg.' + s), 1.12)
    yy_ = np.linspace(.50, .085, 26); q = (yy_ - .085) / .415; R = []; tt = np.linspace(0, 2 * np.pi, 30, endpoint=False)
    for y, u in zip(yy_, q): c = Kn * u + An * (1 - u); rr = np.interp(u, [0, .06, .2, .5, .75, .93, 1], [.056, .050, .046, .058, .066, .060, .064]); back = np.interp(u, [0, .35, .7, 1], [0, .006, .014, .0]); R.append(np.stack([c[0] + np.sin(tt) * rr, np.full(30, y), c[2] + np.cos(tt) * rr - back * (np.cos(tt) < 0) * -np.cos(tt) + .010 * np.maximum(np.cos(tt), 0) ** 8], 1))
    U.add('Greave' + s, loft(R), 'plate', lambda X, s=s: (lambda k: U.w(**{'Foot.' + s: k, 'LowerLeg.' + s: 1 - k}))(smooth(-X[:, 1], -.14, -.08) * .6), 380, imp=1.2, g3=('Greave' + s, 'prism', 4)); e = R[-1]; U.add('GreaveEdge' + s, tube(np.vstack([e, e[:1]]) + [0, .006, 0], .0052, 6, (False, False)), 'verdigris', 'LowerLeg.' + s, 130, g2=('drop',), g3=('drop',))
    U.add('GreaveBuckles' + s, join(*[box((Kn[0] + sx * .064, y, .03), (.008, .020, .026)) for y in (.21, .36)]), 'brass', 'LowerLeg.' + s, 40, mods=[bev(.002)], g2=('drop',), g3=('drop',))
mend(U, 'Lame', 'Pauldron')
M_.boots(mat='plate', shaft=False, sole='plate', tri=420, heel=.010, name='Sabaton', lames=True)
# ---- coffin-lid shield
SC = np.array([.15, 1.12, .30]); O = np.array([(-.085, .40), (.085, .40), (.205, .175), (.105, -.40), (-.105, -.40), (-.205, .175)]); wid = lambda y: np.interp(y, [-.40, .175, .40], [.105, .205, .085]); bow = lambda x, y: .030 * (1 - (x / .205) ** 2)
for i in range(5):
    e0, e1 = -1 + 2 * i / 5, -1 + 2 * (i + 1) / 5; ys_ = np.unique(np.r_[np.linspace(-.40, .175, 14), np.linspace(.175, .40, 7)]); Q = np.array([[(x, y, bow(x, y) + .0016 * np.sin(i * 2.1)) for x in np.linspace(max(-wid(y), e0 * .205) + .001, min(wid(y), e1 * .205) - .001, 7)] for y in ys_ if min(wid(y), e1 * .205) - max(-wid(y), e0 * .205) > .004]); V, F = grid(Q); n_ = len(Q); bk = V - [0, 0, .018]; rim = [*range(7), *[7 * j + 6 for j in range(1, n_)], *[(n_ - 1) * 7 + j for j in range(5, -1, -1)], *[7 * j for j in range(n_ - 2, 0, -1)]]; o = len(V); FF = F + [tuple(x + o for x in q[::-1]) for q in F] + [(rim[j], rim[j] + o, rim[(j + 1) % len(rim)] + o, rim[(j + 1) % len(rim)]) for j in range(len(rim))]; V, F = fix(np.vstack([V, bk]), FF); U.add(f'Lid{i}', (V + SC, F), 'team', 'Shield', 190, dens=1.15, imp=1.6, g2=('lid', 'hull', 40), g3=('lid', 'hull', 24))
def edge(pts, k): return np.array([pts[i] * (1 - u) + pts[(i + 1) % len(pts)] * u for i in range(len(pts)) for u in np.linspace(0, 1, k, endpoint=False)])
e = edge(O, 7); E3 = np.stack([e[:, 0], e[:, 1], np.array([bow(*q) for q in e]) - .009], 1) + SC; U.add('LidRim', tube(np.vstack([E3, E3[:1]]), .0125, 8, (False, False)), 'verdigris', 'Shield', 520, dens=.9, g2=('rim', 'x', 0) if False else ('drop',), g3=('drop',))
for i, y in enumerate((.262, -.255)):
    w = wid(y) + .006; xs = np.linspace(-w, w, 15); Q = np.array([[(x, y + dy, bow(x, y) + d) for x in xs] for dy, d in ((.021, .000), (.020, .0085), (-.020, .0085), (-.021, .000))]); V, F = grid(Q); V, F = outward(V, F, (0, y, -1)); U.add(f'Strap{i}', (V + SC, F), 'plate', 'Shield', 110, g2=('drop',), g3=('drop',)); U.add(f'StrapRiv{i}', join(*[ball(np.array([x, y, bow(x, y) + .009]) + SC, .0075, 8, 5) for x in np.linspace(-w * .85, w * .85, 5)]), 'iron', 'Shield', 90, g2=('drop',), g3=('drop',))
cr = join(*[tf(m, None, SC + [0, 0, .037]) for m in (box((0, .03, 0), (.030, .40, .010)), box((0, .105, 0), (.190, .030, .010)), *[tf(lathe([(0, .008), (.020, .006), (.024, -.004), (0, -.004)], 14), rx(90), q) for q in ((0, .235, 0), (0, -.175, 0), (.098, .105, 0), (-.098, .105, 0))])]); U.add('Cross', cr, 'brass', 'Shield', 260, mods=[bev(.0025)], dens=1.1, imp=1.5, g3=('cross', 'hull', 10)); mend(U, 'Cross')
props.padlock(U, SC + [0, -.02, .062], np.eye(3), 'Shield', s=2.1, name='LidLock', mat='brass'); U.parts[-1]['tri'] = 420; U.parts[-1]['imp'] = 2; mend(U, 'LidLock'); U.add('LidHasp', join(box(SC + [0, .045, .052], (.060, .050, .012)), *[ball(SC + [q, .055, .059], .006, 8, 5) for q in (-.02, .02)]), 'plate', 'Shield', 70, mods=[bev(.002)], g2=('drop',), g3=('drop',))
U.add('Chains', join(chain([SC + (-.19, .165, .040), SC + (-.10, .05, .058), SC + (-.02, .015, .062)], .030, .0038), chain([SC + (.19, .165, .040), SC + (.10, .05, .058), SC + (.02, .015, .062)], .030, .0038)), 'iron', 'Shield', 620, dens=.6, g2=('drop',), g3=('drop',))
U.add('Handle', join(tube([(SH[0] - .085, SH[1], SH[2] + .055), (SH[0] - .055, SH[1], SH[2]), (SH[0] + .055, SH[1], SH[2]), (SH[0] + .085, SH[1], SH[2] + .055)], .013, 10), box(SC + [0, .02, -.004], (.03, .60, .016))), 'wood_dark', 'Shield', 110, g2=('drop',), g3=('drop',))
# ---- long flanged mace
at = lambda m: tf(m, along(SD), SP + SD * .13);      # the old mace's slant and reach: the fight moves are made for them
s = np.linspace(-.26, .66, 14); U.add('Haft', at(tube(np.stack([0 * s, s, 0 * s], 1), np.interp(s, [-.26, .66], [.0175, .0165]), 12)), 'wood_dark', 'Weapon', 130, dens=.7, imp=1.5, g2=('haft', 'prism', 6), g3=('haft', 'prism', 4))
U.add('MaceGrip', at(tube([(0, y, 0) for y in np.linspace(-.24, .02, 24)], .0195 + .0014 * (np.arange(24) % 2), 12)), 'leather_dark', 'Weapon', 170, dens=.8, g2=('drop',), g3=('drop',))
U.add('MacePommel', at(lathe([(.0, -.315), (.018, -.312), (.027, -.295), (.026, -.275), (.018, -.262), (.021, -.250), (.0175, -.245)], 14)), 'brass', 'Weapon', 90, g2=('drop',), g3=('drop',))
U.add('MaceCollars', at(join(*[lathe([(.016, y - .014), (.022, y - .012), (.026, y), (.022, y + .012), (.016, y + .014)], 14) for y in (.16, .42, .60)])), 'brass', 'Weapon', 180, g2=('drop',), g3=('drop',))
fl = []
for k in range(7): pr_ = np.array([(.015, .62), (.040, .64), (.082, .705), (.088, .74), (.072, .80), (.040, .855), (.015, .865)]); V = np.array([(x, y, z) for z, sh in ((.0065, 1), (-.0065, 1)) for x, y in pr_]); m_ = 7; V[[2, 3, 4, 9, 10, 11], 2] *= .35; fl.append(tf(fix(V, [tuple(range(m_)), tuple(range(2 * m_ - 1, m_ - 1, -1))] + [(j, j + m_, (j + 1) % m_ + m_, (j + 1) % m_) for j in range(m_)]), ry(360 / 7 * k)))
U.add('Flanges', at(join(*fl)), 'brass', 'Weapon', 420, mods=[bev(.0015)], dens=1.3, imp=2.2, g2=('mace', 'hull', 46), g3=('mace', 'hull', 14)); U.add('MaceCore', at(lathe([(.0165, .60), (.026, .615), (.030, .74), (.026, .86), (.030, .872), (.022, .885), (.014, .92), (.0, .985)], 16)), 'brass', 'Weapon', 170, g2=('mace', 'hull', 46), g3=('mace', 'hull', 14))
props.tag(U, (.118, .93, .205), rx(-10) @ ry(30), 'Hips', size=(.062, .096))
if __name__ == '__main__': U.build(sys.argv[1] if len(sys.argv) > 1 else '/tmp/cc/out/gravewardens')
