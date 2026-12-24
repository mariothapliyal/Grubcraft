"""The Concord's skeletal horse in the rider's own space (game axes, metres), on the H_* joints: skull and jaw, neck, ribs, legs, hooves,
tail, face armour and bridle, cloth. Leg and back bones are BodyParts3D bones stretched to a horse's length (CC BY 4.0); the skull is ours."""
from coat import *
import skeleton as sk


def bones(U):
    b = sk.B(); P = U.rig.P; add = U.add
    # ---- back: tall spines over the shoulders, neck in a rising curve
    names = [n + ' thoracic vertebra' for n in 'Second Third Fourth Fifth Sixth Seventh Eighth Ninth Tenth Eleventh Twelfth'.split()] + [n + ' lumbar vertebra' for n in 'First Second Third Fourth'.split()]
    line = bez([(0, .875, .46), (0, .865, .30), (0, .845, .05), (0, .835, -.18), (0, .835, -.36), (0, .80, -.56)], 60); s = np.linspace(0, len(line) - 1, 15).astype(int)
    for k, (n, i) in enumerate(zip(names, s)):
        V, F = b[n]; c = V.mean(0); z = V[:, 1].max() - V[:, 1].min(); W = (V - c) @ rx(-90).T * [1.25, 1.35, 1.35]; W[:, 1] = np.where(W[:, 1] > 0, W[:, 1] * (1.9 - .9 * k / 14), W[:, 1]); p = line[i]; bone = 'H_Spine2' if k < 7 else ('H_Spine1' if k < 11 else 'H_Pelvis')
        Q = W + p; Q[:, 1] = np.minimum(Q[:, 1], np.where(Q[:, 2] < .54, back(Q[:, 2]) - .030, 9)); add(f'Back{k}', (Q, F), 'bone', bone, 60, imp=.5, g2=('back', 'prism', 5), g3=('drop',))
    neck = bez([P['H_Neck1'] + [0, .0, -.03], P['H_Neck1'] * .5 + P['H_Neck2'] * .5 + [0, .012, .035], P['H_Neck2'] + [0, .01, .012], P['H_Head'] + [0, -.005, -.035]], 60); T = nz(np.gradient(neck, axis=0))
    for k, n in enumerate(['Seventh cervical vertebra', 'Sixth cervical vertebra', 'Fifth cervical vertebra', 'Fourth cervical vertebra', 'Third cervical vertebra', 'Axis', 'Atlas']):
        V, F = b[n]; c = (V.max(0) + V.min(0)) / 2; i = int(5 + k * 8); d = T[i]; up = nz(np.cross(d, [1, 0, 0]) * -1); up = up if up[2] < 0 else -up; R = np.stack([[1, 0, 0], d, nz(np.cross([1., 0, 0], d))], 1); h = np.ptp(V[:, 1]); W = (V - c) * [2.05, 3.1 if n != 'Axis' else 2.0, 2.0]; q = W @ R.T + neck[i]; add(f'Neck{k}', (q, F), 'bone', 'H_Neck1' if k < 4 else ('H_Neck2' if k < 6 else 'H_Head'), 420, imp=1.3, g2=(f'neck{k // 4}', 'prism', 6), g3=('neck', 'prism', 3))
    add('NeckCord', tube(neck + [0, -.004, 0], .021, 9), 'bone_dark' if 'bone_dark' in mats.SPEC else 'bone', U_neck(U), 120, g2=('drop',), g3=('drop',))
    # ---- ribs: flattened hoops from the back to the breastbone
    for i in range(11):
        z = .43 - i * .064; w = .135 + .125 * np.sin(np.pi * min(1, (i + 2) / 13)) ** .7; top = np.interp(z, line[::-1, 2], line[::-1, 1]) - .01; dp = .40 - .012 * i; a = np.linspace(.10, 2.95 if i < 8 else 2.95 - .28 * (i - 7), 18)
        for sx in (-1, 1): p = np.stack([sx * np.sin(a) * w, top - (1 - np.cos(a)) * dp / 2, z - .05 * np.sin(a) - .035 * a / 3], 1); r = np.interp(np.linspace(0, 1, 18), [0, .1, .5, 1], [.013, .012, .015, .010]); add(f'Rib{i}{sx}', tube(p, r, 8, flat=.52, hint=(0, 0, 1)), 'bone', 'H_Spine2' if i < 6 else 'H_Spine1', 90, imp=.7 if i < 4 else .35, g2=('drop',) if i > 4 else None, g3=('drop',))
    add('Breastbone', tube(bez([(0, .60, .50), (0, .505, .44), (0, .46, .20), (0, .50, -.02)], 20), np.linspace(.030, .016, 20), 10, flat=.6), 'bone', 'H_Spine2', 160, g3=('drop',))
    # ---- shoulder blades, haunch
    for s, S in (('L', 'Left'), ('R', 'Right')):
        sx = 1 if s == 'L' else -1; V, F = b[S + ' scapula']; c = V.mean(0); add('Blade' + s, (((V - c) * [.75, 1.75, 1.5]) @ rx(28).T @ rz(-6 * sx).T + [sx * .118, .745, .36], F), 'bone', 'H_Spine2', 200, imp=.8, g3=('drop',))
        add('Haunch' + s, tube(bez([(sx * .05, .800, -.30), (sx * .135, .800, -.36), (sx * .165, .735, -.47), (sx * .10, .69, -.58), (sx * .04, .67, -.62)], 22), np.interp(np.linspace(0, 1, 22), [0, .3, .5, 1], [.026, .030, .040, .018]), 12, flat=.62), 'bone', 'H_Pelvis', 200, imp=.6, g3=('drop',))
        fem, tib, hum = b[S + ' femur'], b[S + ' tibia'], b[S + ' humerus']
        def ends(V, q=.03): return V[V[:, 1] > V[:, 1].max() - q].mean(0), V[V[:, 1] < V[:, 1].min() + q].mean(0)
        for pre in 'FH':
            J = [P[f'H_{pre}{n}.{s}'] for n in ('Upper', 'Lower', 'Cannon', 'Hoof')]
            for n, m, a_, b_, wd in (('Upper', fem if pre == 'H' else hum, J[0], J[1], 1.25 if pre == 'H' else 1.1), ('Lower', tib, J[1], J[2], 1.18)):
                V, F = m; h, t = ends(V); add(f'{pre}{n}{s}', (sk.seg(h, t, a_ + [0, .010, 0], b_ - [0, .006, 0], wid=wd)(V), F), 'bone', f'H_{pre}{n}.{s}', 380, imp=1.2, g3=(f'{pre}{n}{s}', 'prism', 3))
            c0, c1 = J[2], J[3]; t = np.linspace(0, 1, 16); r = np.interp(t, [0, .06, .14, .3, .7, .86, .95, 1], [.030, .040, .034, .0225, .021, .029, .036, .028])
            add(f'{pre}Cannon{s}', join(tube(c0 + (c1 - c0) * t[:, None], r, 14), *[tube([c0 + (c1 - c0) * u + [k * .017, 0, -.016] for u in (.06, .4, .72)], [.010, .007, .004], 7) for k in (-1, 1)], *[ball(c0 + [k * .016, .012, .010 * j], .019, 10, 7) for k in (-1, 1) for j in (-1, 1)]), 'bone', f'H_{pre}Cannon.{s}', 330, imp=1.2, g3=(f'{pre}Cannon{s}', 'prism', 3))
            # pastern and iron-bound hoof; the sole stays level
            y0 = -.440; fx, fz = c1[0], c1[2]; add(f'{pre}Pastern{s}', join(tube([c1 + [0, -.012, 0], c1 + [0, -.05, .022], c1 + [0, -.100, .040]], [.029, .020, .026], 12), *[ball(c1 + [k * .017, -.012, -.022], .012, 8, 6) for k in (-1, 1)]), 'bone', f'H_{pre}Hoof.{s}', 150, g3=('drop',))
            e = np.linspace(0, 2 * np.pi, 28, endpoint=False); top = c1[1] - .092; R = [np.stack([fx + np.sin(e) * q * .96, np.full(28, y) - (.016 * (1 - np.cos(e)) / 2 * u), fz + dz + np.where(np.cos(e) > 0, np.cos(e) * q * 1.12, np.cos(e) * q * .80)], 1) for y, q, dz, u in ((top + .008, .026, .040, 1), (top, .044, .042, 1), (top - .008, .046, .043, 1), (y0 + .022, .062, .054, 0), (y0 + .020, .066, .054, 0), (y0, .067, .054, 0))]; add(f'{pre}Hoof{s}', loft(R), 'blackiron', f'H_{pre}Hoof.{s}', 190, g3=(f'{pre}Hoof{s}', 'hull', 8))


def U_neck(U):
    P = U.rig.P
    def wf(X): h = X[:, 1]; a, b = smooth(h, P['H_Neck2'][1] - .06, P['H_Neck2'][1] + .06), smooth(h, P['H_Head'][1] - .06, P['H_Head'][1] + .02); return U.w(H_Neck1=1 - a, H_Neck2=a * (1 - b), H_Head=b)
    return wf


def head(U):
    P = U.rig.P; f = nz(P['H_Head'] * 0 + [0, 1.075 - 1.31, 1.30 - .88]); u = nz(np.cross(f, [1., 0, 0])); u = u if u[1] > 0 else -u; R = np.stack([[1., 0, 0], u, f], 1); o = P['H_Head'] + [0, .012, -.02]; A = lambda V: np.asarray(V, float) @ R.T + o; J = P['H_Jaw']
    # skull frame: x side, y up from the face line, z along the face, .50 long
    S = np.array([(0, .030, .030, -.030), (.04, .050, .052, -.045), (.10, .058, .060, -.040), (.155, .074, .062, -.040), (.20, .076, .058, -.045), (.26, .058, .048, -.055), (.32, .045, .038, -.055), (.38, .036, .026, -.048), (.43, .031, .012, -.040), (.47, .034, -.004, -.036), (.500, .030, -.014, -.034), (.512, .014, -.020, -.030)]); e = np.linspace(0, 2 * np.pi, 36, endpoint=False)
    L = loft([np.stack([np.sign(np.sin(e)) * np.abs(np.sin(e)) ** .85 * w, (a + b) / 2 + np.sign(np.cos(e)) * np.abs(np.cos(e)) ** .85 * (a - b) / 2, np.full(36, z)], 1) for z, w, a, b in S]); ms = [L]
    for s in (-1, 1): ms += [ring((s * .070, .016, .165), .034, .0095, (s, .25, .25), 24, 8), tube(bez([(s * .074, -.012, .20), (s * .088, -.020, .13), (s * .070, -.006, .05), (s * .046, .0, .02)], 16), [.013] * 4 + [.010] * 12, 9), tube(bez([(s * .066, -.014, .22), (s * .052, -.020, .30), (s * .040, -.024, .37)], 10), np.linspace(.011, .004, 10), 8), tube([(s * .008, .030, .36), (s * .007, .024, .42), (s * .003, .012, .462)], [.010, .008, .003], 8), ball((s * .030, -.022, -.005), .020, 10, 8)]
    V, F, _ = modded(*join(*ms), [('REMESH', dict(mode='VOXEL', voxel_size=.0035)), ('SMOOTH', dict(factor=.5, iterations=5))])
    def pit(V, c, r, k=1.0): d = V - c; m = np.linalg.norm(d * [1, k, 1], axis=1); return np.where((m < r)[:, None], c + d * (r / np.maximum(m, 1e-4))[:, None], V)
    for s in (-1, 1):
        V = pit(V, [s * .082, .016, .165], .031); V = pit(V, [s * .067, .022, .085], .026)
        for z, r in ((.405, .017), (.425, .017), (.443, .014)): V = pit(V, [s * .030, .004, z], r)
    V, F, _ = modded(V, F, [('REMESH', dict(mode='VOXEL', voxel_size=.003)), ('SMOOTH', dict(factor=.5, iterations=2))]); V = V + nz(V - [0, 0, .2]) * (.0016 * fbm(V, 40, 3, 2))[:, None]; U.add('Skull', (A(V), F), 'bone', 'H_Head', 1500, dens=1.3, imp=2.2, g3=('skullh', 'hull', 24))
    U.add('Molars', A_(A, [box((s * .034, -.058, .245 + i * .021), (.013, .018, .018)) for s in (-1, 1) for i in range(6)] + [box((x * .0088, -.040 - .001 * abs(x), .506 - .0022 * x * x), (.0078, .020, .008)) for x in range(-3, 4)]), 'bone', 'H_Head', 170, mods=[('BEVEL', dict(width=.002, segments=1))], g2=('drop',), g3=('drop',))
    U.add('Eyes', A_(A, [ball((s * .064, .014, .165), .0165, 12, 8) for s in (-1, 1)]), 'mint', 'H_Head', 100, imp=2, g3=('drop',))
    # jaw: two rami joining at the chin
    m = []
    for s in (-1, 1): m += [tube(bez([(s * .056, -.020, .045), (s * .058, -.075, .055), (s * .050, -.115, .11), (s * .034, -.100, .24), (s * .022, -.076, .38), (s * .014, -.062, .475)], 26), np.interp(np.linspace(0, 1, 26), [0, .25, .45, 1], [.014, .024, .021, .013]), 10, flat=.5, hint=(0, 1, 0))]
    m += [ball((0, -.064, .470), .022, 14, 9, (1.1, .62, 1.3))]; V, F, _ = modded(*join(*m), [('REMESH', dict(mode='VOXEL', voxel_size=.0035)), ('SMOOTH', dict(factor=.5, iterations=5))]); U.add('Jaw', (A(V), F), 'bone', 'H_Jaw', 520, imp=1.5, g2=('jaw', 'hull', 26), g3=('skullh', 'hull', 24))
    U.add('JawTeeth', A_(A, [box((s * .032, -.078, .235 + i * .021), (.011, .020, .018)) for s in (-1, 1) for i in range(6)] + [box((x * .0084, -.056 - .001 * abs(x), .497 - .0022 * x * x), (.0074, .018, .007)) for x in range(-3, 4)]), 'bone', 'H_Jaw', 170, mods=[('BEVEL', dict(width=.002, segments=1))], g2=('drop',), g3=('drop',))
    # ---- green-bronze face armour with a raised keel, eye arches and a roundel
    z = np.linspace(.005, .455, 34); a = np.linspace(-1, 1, 33); w = np.interp(z, S[:, 0], S[:, 1]); t_ = np.interp(z, S[:, 0], S[:, 2]); G = []
    for q, ww, tt in zip(z, w, t_):
        g = 1.42 - .62 * np.exp(-((q - .168) / .042) ** 2) - .35 * smooth(q, .30, .455) - .3 * smooth(-q, -.05, 0); th = a * g; G.append(np.stack([np.sin(th) * (ww + .011), tt + .010 - (1 - np.cos(th)) * (tt + .035) + .011 * np.exp(-(a / .07) ** 2) + .004 * np.exp(-((np.abs(a) - .93) / .05) ** 2), np.full(33, q) + .012 * a * a * (q > .44)], 1))
    V, F = grid(np.array(G)); V = A(V); F = up(F, V, u); U.add('FacePlate', (V, F), 'verdigris', 'H_Head', 620, sheet=True, th=.006, dens=1.3, imp=2.2, g3=('skullh', 'hull', 24))
    U.add('Roundel', A_(A, [tf(lathe([(0, .016), (.008, .013), (.012, .006), (.024, .008), (.031, .010), (.034, .004), (.034, -.004)], 24), rx(6), (0, .076, .105)), tf(lathe([(.0, .085), (.004, .05), (.010, .012), (.014, .0)], 12), rx(-10), (0, .085, .105))] + [ball((s * (.050 - .06 * abs(q - .25)), .036 - .25 * max(q - .2, 0) * .3, q), .0055, 8, 5) for s in (-1, 1) for q in (.26, .32, .38)]), 'brass', 'H_Head', 230, g3=('drop',))
    for s in (-1, 1): ear = grid(np.array([[(s * (.040 + .020 * np.sin(k)) * 1.0, .050 + .105 * v, .020 + .024 * np.sin(k * 1.0) * (1 - v) ** .6 * 0 + (k / 1.5) * .024 * (1 - v) ** .6) for k in np.linspace(-1.5, 1.5, 7)] for v in np.linspace(0, 1, 7)])); V = A(ear[0]); U.add(f'EarPlate{s}', (V, up(ear[1], V, R @ [s, 0, 0], 20)), 'verdigris', 'H_Head', 60, sheet=True, th=.006, g2=('drop',), g3=('drop',))
    U.add('Bridle', A_(A, [tube([(np.sin(k) * ww, .5 * (tt + bb) + np.cos(k) * (tt - bb) / 2, q) for k in np.linspace(-2.6, 2.6, 22)], .0062, 6, flat=.5) for q, ww, tt, bb in ((.375, .047, .042, -.105), (.045, .066, .072, -.075))] + [tube([(s * .064, -.01, .05), (s * .062, -.045, .22), (s * .045, -.040, .375), (s * .038, -.052, .435)], .0060, 6, flat=.5) for s in (-1, 1)]), 'leather', 'H_Head', 320, imp=1.0, g2=('drop',), g3=('drop',))
    U.add('Bit', A_(A, [ring((s * .042, -.054, .438), .019, .0038, (1, 0, 0), 18, 6) for s in (-1, 1)] + [tube([(-.042, -.054, .438), (.042, -.054, .438)], .005, 6)]), 'brass', 'H_Head', 150, g2=('drop',), g3=('drop',)); return [A([s * .046, -.066, .430]) for s in (-1, 1)]


def A_(A, ms): V, F = join(*ms); return A(V), F


def tail(U):
    P = U.rig.P
    def wf(X): d = np.linalg.norm(X - P['H_Tail1'], axis=1); a, b = smooth(d, .16, .30), smooth(d, .42, .58); return U.w(H_Tail1=1 - a, H_Tail2=a * (1 - b), H_Tail3=b)
    rng = np.random.default_rng(4)
    for k in range(9):
        o = (k - 4) / 4; L = 1 - .22 * abs(o) * rng.uniform(.6, 1); p = bez([(o * .02, .775, -.56), (o * .045, .775, -.72), (o * .075, .60 , -.86 - .02 * rng.normal()), (o * .085 + .02 * rng.normal(), .60 - .36 * L, -.90 + .02 * rng.normal()), (o * .06 + .03 * rng.normal(), .60 - .78 * L, -.86 + .03 * rng.normal())], 26); s = np.linspace(0, 1, 26); r = np.interp(s, [0, .2, .6, .9, 1], [.018, .026, .024, .012, .002]) * (1 + .15 * np.sin(s * 19 + k)); U.add(f'Tail{k}', tube(p, r, 9, flat=.6), 'hair', wf, 130, imp=.9, g2=('tail', 'bent', 6), g3=('tail', 'prism', 4) if k == 4 else ('drop',))
    U.add('TailBand', ring((0, .775, -.655), .034, .010, (0, .1, 1), 18, 8), 'verdigris', 'H_Tail1', 80, g2=('drop',), g3=('drop',))


# ---- cloth over the horse: a surface h(z, side) from the back down to a ragged hem
def half(z): return np.interp(z, [-.72, -.60, -.42, -.15, .15, .38, .52, .60], [.13, .215, .272, .275, .268, .255, .205, .13])
def back(z): return np.interp(z, [-.72, -.60, -.42, -.20, .10, .30, .42, .52, .60], [.80, .865, .905, .900, .905, .945, .965, .955, .90])


def on_cloth(z, t, sx, off=0.0, hem=.20):
    """t: 0 = on the spine, .38 = at the widest, 1 = hem"""
    z, t = np.broadcast_arrays(np.asarray(z, float), np.asarray(t, float)); a = np.clip(t / .38, 0, 1) * np.pi / 2; dn = np.clip((t - .38) / .62, 0, 1); hw, bk = half(z), back(z); r = .26
    f = dn ** 1.1 * (.020 * np.sin(z * 34 + 1.2 * np.sin(z * 9)) + .009 * np.sin(z * 71 + 2)); x = hw * np.sin(a) ** .85 + .030 * dn + f + off * np.clip(np.sin(a) + .2, 0, 1); y = bk - r * (1 - np.cos(a) ** 1.0) * 1.0 - dn * (bk - r - hem) + off * np.cos(a); return np.stack([sx * x, y, z + .012 * dn * np.sin(z * 34 + .8)], -1)


def cloth_w(U):
    def wf(X): z = X[:, 2]; a, b = smooth(z, -.42, -.16), smooth(z, .06, .30); return U.w(H_Pelvis=1 - a, H_Spine1=a * (1 - b), H_Spine2=b)
    return wf


def caparison(U):
    z = np.linspace(-.70, .565, 120); t = np.concatenate([np.linspace(-1, -.38, 26), np.linspace(-.38, .38, 40)[1:-1], np.linspace(.38, 1, 26)]); G = np.array([np.where((t < 0)[:, None], on_cloth(np.full(len(t), q), np.abs(t), -1), on_cloth(np.full(len(t), q), np.abs(t), 1)) for q in z]); w = cloth_w(U)
    # ragged hem
    r = .045 * np.abs(np.sin(z * 21)) ** .5 + .02 * np.sin(z * 90); G[:, :, 1] += np.clip((np.abs(t) - .8) / .2, 0, 1)[None] * r[:, None]
    V, F = grid(G); F = up(F, V, (0, 1, 0), 59 * (len(t) - 1) + len(t) // 2); V = cloth.puff(V, .005, 16, 3); U.add('Caparison', (V, F), 'wool', w, 2100, sheet=True, th=.010, imp=1.8, dens=1.0, g3=('capar', 'hull', 44))
    # team strips over the skirt, each its own length, with a brass stud at the top
    st = []; rng = np.random.default_rng(8)
    for s in (-1, 1):
        for k, q in enumerate(np.linspace(-.60, .47, 8)):
            n = 16; tt = np.linspace(.52, 1.05 + .05 * rng.random(), n); d = np.linspace(-1, 1, 7) * .044; P = np.array([on_cloth(q + d, np.full(7, a), s, .024) - [0, max(0, a - 1) * 0, 0] for a in tt]); P[-1, :, 1] += .022 * np.abs(np.linspace(-1, 1, 7)); V, F = grid(P); U.add(f'Strip{s}{k}', (V, up(F, V, (s, 0, 0))), 'team', w, 90, sheet=True, th=.005, imp=1.6, dens=1.0, g3=('drop',) if k % 2 else (f'st{s}{k}', 'hull', 6)); st.append(ball(P[0, 3] + [s * .004, 0, 0], .013, 10, 6, (.6, 1, 1)))
    U.add('Studs', join(*st), 'brass', w, 260, g2=('drop',), g3=('drop',))
    for nme, z0, mat in (('BorderF', .556, 'brass'), ('BorderB', -.69, 'brass')):
        t2 = np.linspace(-1, 1, 70); p = np.array([on_cloth(z0, abs(a), -1 if a < 0 else 1, .004) for a in t2]); U.add(nme, tube(p, .0085, 7), 'velvet', w, 200, g2=('drop',), g3=('drop',))


def saddle(U):
    z = np.linspace(-.24, .27, 22); a = np.linspace(-1, 1, 23); G = np.array([[on_cloth(q, abs(k) * .30, -1 if k < 0 else 1, .022 + .012 * np.cos(k * 1.4)) + [0, np.interp(q, [-.24, -.17, -.05, .14, .22, .27], [.080, .058, .0, .0, .055, .085]) * (1 - k * k) ** .5, 0] for k in a] for q in z]); V, F = grid(G); U.add('Saddle', (V, up(F, V, (0, 1, 0))), 'leather', 'H_Spine1', 420, sheet=True, th=.022, imp=1.1, g3=('drop',))
    for s in (-1, 1): z = np.linspace(-.17, .15, 14); G = np.array([[on_cloth(q, k, s, .020) for q in z] for k in np.linspace(.24, .74, 14)]); G[-3:, :, 2] = G[-3:, :, 2] * np.array([.97, .9, .75])[:, None]; V, F = grid(G); U.add(f'Flap{s}', (V, up(F, V, (s, 0, 0))), 'leather', 'H_Spine1', 170, sheet=True, th=.010, g3=('drop',))
