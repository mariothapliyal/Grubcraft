"""Four-legged beasts on today's rigs: goat, boar, hare, jackal, dog."""
import sys
import numpy as np
from kit import *
from mats import *


def V3(*a): return np.array(a, float)
def hc(c): return hx(c)


class Beast:
    def __init__(s, name): s.n = name; s.rig = Rig(f'{OLD}/creatures/{name}/{name}.glb'); s.h = dict(zip(s.rig.names, s.rig.head)); s.B = Body(); s.P = []; s.low = []; s.T = {}

    def legs(s, fr, hr, foot, ground=.012, fx=1.0):
        """fr, hr: radii at shoulder, elbow, knee, mid cannon, pastern. foot: 'hoof' | 'paw', size"""
        for k in ('F', 'H'):
            U, L = s.h[f'Leg.{k}L.U'], s.h[f'Leg.{k}L.L']; r = fr if k == 'F' else hr; x = U[0]; top = U + V3(.0, .06 * U[1] / .5, 0); fz = U[2] + (.0 if k == 'F' else .02); F = V3(x, foot[1] * .9, fz); m = (U + L) / 2 + V3(0, 0, .012 if k == 'F' else -.004)
            n = len(s.B.q); kk = r[0] * .7
            s.B.cone(top, m, r[0], r[1], k=kk, sq=.8).cone(m, L, r[1], r[2], k=r[1] * .7); s.B.ell(L, (r[2] * 1.05, r[2] * 1.25, r[2] * 1.2), k=r[2] * .5)
            c = L * .45 + F * .55; s.B.cone(L, c, r[2] * .9, r[3], k=r[3]).cone(c, F + V3(0, foot[1] * .5, 0), r[3], r[4], k=r[3]); s.B.ell(F + V3(0, foot[1] * .75, 0), (r[4] * 1.2, r[4] * 1.15, r[4] * 1.3), k=r[4] * .6)
            if foot[0] == 'paw':
                w = foot[1]; s.B.ell(F + V3(0, -w * .25, w * .55), (w * .75, w * .62, w * 1.15), k=w * .4)
                for i in (-1.5, -.5, .5, 1.5): s.B.ell(F + V3(i * w * .36, -w * .42, w * (1.45 - .12 * i * i)), (w * .22, w * .42, w * .5), k=w * .12)
            s.B.mirror(n)
            for sd, S in ((1, 'L'), (-1, 'R')):
                b = f'Leg.{k}{S}.L'; f = F * [sd, 1, 1]
                if foot[0] == 'hoof':
                    w = foot[1]
                    for q in (-1, 1):
                        R = [[(f[0] + q * w * .42 + w * .36 * g * np.cos(t), y, f[2] + zz + w * lz * np.sin(t)) for t in np.linspace(0, 2 * np.pi, 9)[:-1]] for y, zz, g, lz in ((w * 1.5, w * .1, .85, .62), (w * .7, w * .25, 1, .85), (0, w * .4, 1.08, 1.05))]
                        s.P.append(loft(R, 'hoof', bone=b, crease=60, keep=1))
                pts = [(U + V3(0, .02, 0)) * [sd, 1, 1], L * [sd, 1, 1], (F * [1, 0, 1] + V3(0, .0, foot[1] * .3)) * [sd, 1, 1]]
                q = tube(pts, [r[1] * .95, r[2] * 1.05, max(r[4] * 1.35, r[3])], None, sides=4, n=3, prism=False, bone=[f'Leg.{k}{S}.U', b]); s.low.append(q)
                s.T[f'Leg.{k}{S}.U'] = (tuple(U * [sd, 1, 1]), tuple((L * [sd, 1, 1]) + V3(0, .01, 0)), r[1] * .7); s.T[b] = (tuple(L * [sd, 1, 1] - V3(0, .01, 0)), tuple(f), 0)

    def ear(s, a, tip, w, f, mat, cup=1.0, thick=.004, n=8):
        for sd, S in ((1, 'L'), (-1, 'R')):
            A, Tt = V3(*a), V3(*tip); mid = (A + Tt) / 2 + nz(np.cross(Tt - A, V3(0, 0, 1))) * 0; ax = spline([A, mid, Tt], n); t = np.linspace(0, 1, n); ww = w * np.clip(np.sin(np.pi * np.clip(t * .82 + .17, 0, 1)) ** .8, .04, 1); ff = nz(f); side = nz(np.cross(nz(Tt - A), ff)); u = np.linspace(-1, 1, 7)
            G = np.array([[p + side * r * q + ff * r * cup * (q * q - .3) for q in u] for p, r in zip(ax, ww)]); G[..., 0] *= sd; s.P.append(sheet(G, thick, mat, bone=f'Ear.{S}', share=2, keep=3)); s.T[f'Ear.{S}'] = (tuple(A * [sd, 1, 1]), tuple(Tt * [sd, 1, 1]))

    def eyes(s, V, y, z, r, mat=None):
        for sd in (1, -1): s.P.append(ball((surf(V, y, z, r, sd) - sd * r * .55, y, z), (r, r, r * 1.12), mat or eye_(), bone='Head', keep=1))

    def done(s, V, F, mat, flow, tris, size=1024, **kw):
        b = Part(V, F, mat, flow=flow, bone=[k for k in s.T if 'Ear' not in k]); s.P.insert(0, b)
        for q in s.low: q.mat = mat
        build(s.n, s.P, tris, size, s.rig, s.rig.weights(s.T), low=s.low, sub='creatures', ao_dist=.3, **kw)


def flowq(V, legy, neck=None, headz=9, down=-.45):
    x, y, z = V.T; f = np.stack([0 * x, down + 0 * x, -1 + 0 * x], 1); l = ss(legy, legy * .7, y)[:, None]; f = f * (1 - l) + V3(0, -1, -.1) * l
    if neck: k = ss(neck[0], neck[0] + .12, z)[:, None]; f = f * (1 - k) + V3(*neck[1]) * k
    h = ss(headz, headz + .05, z)[:, None]; return nz(f * (1 - h) + V3(0, .3, -.95) * h)


def goat():
    b = Beast('goat'); B = b.B
    B.ell((0, .70, .12), (.125, .165, .24), k=.08).ell((0, .67, -.12), (.142, .165, .23), k=.08).ell((0, .71, -.27), (.115, .145, .15), k=.08).ell((0, .60, .24), (.075, .10, .09), k=.06)
    B.chain([(0, .835, .18), (0, .825, -.1), (0, .84, -.28), (0, .79, -.38)], [.03] * 4, k=.06).chain([(0, .74, .24), (0, .84, .37), (0, .93, .47)], [.095, .066, .052], k=.07).cone((0, .66, .30), (0, .88, .48), .05, .035, k=.05)
    B.ell((0, .945, .53), (.048, .05, .066), k=.04).cone((0, .94, .56), (0, .855, .685), .043, .031, k=.04).cone((0, .89, .55), (0, .835, .665), .032, .024, k=.03).ell((0, .84, .692), (.031, .026, .022), k=.02)
    B.cone((0, .77, -.40), (0, .82, -.47), .024, .014, k=.02); b.legs((.075, .048, .029, .019, .019), (.085, .056, .029, .019, .019), ('hoof', .028)); V, F = B.mesh(.0045, 7600, .008, 28)
    def col(P, N, n):
        x, y, z = P.T; c = mix(hx('#b5a78f'), hx('#ddd2bc'), n * 1.2 - .1); c = mix(c, hx('#6e5c4a'), ss(.50, .68, noise(P, 3.2, 3, 7)) * .55 * ss(.3, .5, y)); c = mix(c, hx('#4d4034'), ss(.34, .2, y) * .8); c = mix(c, hx('#8b7965'), ss(.82, .86, y) * ss(.3, .1, z)); hd = ss(.5, .55, z); c = mix(c, hx('#4a3c30'), hd * ss(.055, .02, np.abs(x)) * .6); return mix(c, hx('#7a6457'), ss(.68, .70, z) * .8)
    m = fur(col, 560, .05, shag=.9); b.eyes(V, .948, .565, .0115, eye_('#8a6a28', .1))
    for s in (1, -1):
        h = [(s * .026, .985, .50), (s * .040, 1.06, .475), (s * .062, 1.085, .40), (s * .085, 1.045, .325), (s * .095, .985, .30)]; b.P.append(tube(h, [.019, .018, .015, .010, .003], horn_('#2e2822', '#6f6352'), sides=8, n=16, lump=.07, bone='Head'))
        for z, x in ((.678, .014),): b.P.append(ball((s * x, .85, z + .034), (.006, .005, .004), black, res=1, bone='Head', keep=0))
    R = np.random.default_rng(3)
    for i in range(9): x, z = R.uniform(-.012, .012), R.uniform(.60, .655); b.P.append(tube([(x, .835, z), (x * 1.5, .78, z + .008), (x * 1.2, .715 + R.uniform(0, .03), z - .005)], [.013, .010, .002], m, sides=5, n=6, bone='Head', keep=2 if i < 3 else 1))
    b.ear((.045, .935, .505), (.135, .915, .475), .024, (.1, .1, 1), m); b.T.update({'Spine': ((0, .68, -.26), (0, .69, .2), .08), 'Neck': ((0, .72, .27), (0, .91, .46), .04), 'Head': ((0, .94, .52), (0, .86, .68), .03), 'Tail': ((0, .775, -.41), (0, .82, -.47))})
    b.done(V, F, m, flowq(V, .5, (.28, (0, -.8, -.6)), .5, -.8), (9500, 3000, 950, 280))


def boar():
    b = Beast('boar'); B = b.B
    B.ell((0, .47, .13), (.155, .19, .25), k=.08).ell((0, .445, -.12), (.145, .165, .24), k=.08).ell((0, .455, -.27), (.125, .15, .15), k=.08).chain([(0, .64, .20), (0, .655, .08), (0, .605, -.15), (0, .55, -.36)], [.05, .05, .04, .04], k=.07)
    B.cone((0, .50, .24), (0, .485, .44), .15, .108, k=.08).cone((0, .485, .44), (0, .385, .66), .098, .044, k=.06).cone((0, .42, .46), (0, .345, .64), .07, .036, k=.05).cone((0, .378, .66), (0, .362, .725), .043, .040, k=.02)
    B.ell((.055, .43, .50), (.04, .06, .06), k=.03).ell((-.055, .43, .50), (.04, .06, .06), k=.03); b.legs((.09, .058, .034, .024, .022), (.10, .062, .034, .024, .022), ('hoof', .030)); B.chain([(0, .53, -.39), (0, .49, -.45), (0, .37, -.465)], [.014, .010, .008], k=.02); V, F = B.mesh(.0048, 7800, .006, 30)
    def col(P, N, n):
        x, y, z = P.T; c = mix(hx('#33271f'), hx('#5e4b3b'), n * 1.3 - .15); c = mix(c, hx('#7d6a55'), ss(.48, .7, noise(P, 13, 3, 4)) * .4 * ss(.35, .5, y)); c = mix(c, hx('#1f1814'), np.maximum(ss(.24, .12, y), ss(.6, .66, y) * .7)); c = mix(c, hx('#6f5b4a'), ss(.5, .6, z) * .5); c = mix(c, hx('#3d2d27'), ss(.70, .715, z)); return mix(c, hx('#4b3a2a'), ss(.2, 0, y) * .6)
    m = fur(col, 420, .06, shag=1.2); b.eyes(V, .485, .535, .0095)
    for s in (1, -1):
        b.P.append(tube([(s * .040, .36, .635), (s * .068, .365, .65), (s * .082, .415, .645), (s * .076, .445, .635)], [.011, .010, .007, .002], horn_('#8d7a55', '#e6dabc'), sides=7, n=9, bone='Head')); b.P.append(ball((s * .014, .372, .728 + .032), (.007, .010, .005), black, res=1, bone='Head', keep=0))
    R = np.random.default_rng(5)
    for i in range(54):
        z = .36 - i * .0125 + R.uniform(-.01, .01); y = np.interp(z, [-.4, -.15, .08, .2, .36], [.565, .635, .695, .68, .60]); x = R.uniform(-.018, .018); l = R.uniform(.05, .095) * (1 if z > -.1 else .7); b.P.append(tube([(x, y - .015, z), (x * 1.6, y + l * .45, z - l * .35), (x * 2, y + l * .55, z - l * .95)], [.010, .007, .001], m, sides=4, n=4, prism=False, bone=['Spine', 'Neck'], keep=1 if i % 3 else 2, share=.4))
    b.ear((.075, .565, .43), (.115, .675, .40), .033, (.3, .1, 1), m); b.T.update({'Spine': ((0, .47, -.27), (0, .49, .16), .1), 'Neck': ((0, .5, .24), (0, .49, .40), .1), 'Head': ((0, .47, .45), (0, .37, .70), .05), 'Tail': ((0, .51, -.41), (0, .37, -.465))})
    b.done(V, F, m, flowq(V, .33, (.2, (0, -.3, -1)), .44, -.5), (10500, 3300, 1000, 300))


def hare():
    b = Beast('hare'); B = b.B
    B.ell((0, .205, .02), (.066, .072, .13), k=.04).ell((0, .215, -.12), (.076, .088, .115), k=.05).cone((0, .225, .08), (0, .295, .175), .05, .038, k=.04).ell((0, .318, .215), (.036, .040, .052), k=.03).cone((0, .31, .235), (0, .295, .285), .027, .019, k=.02).ell((0, .285, .27), (.016, .013, .02), k=.012)
    n = len(B.q); B.ell((.052, .195, -.115), (.034, .080, .078), k=.03, y=(0, 1, .3)).cone((.062, .165, -.09), (.066, .10, -.17), .034, .019, k=.02).cone((.066, .10, -.17), (.066, .028, -.155), .017, .013, k=.012).cone((.066, .020, -.165), (.066, .016, -.045), .014, .016, k=.012)
    B.cone((.038, .19, .09), (.04, .10, .092), .028, .014, k=.02).cone((.04, .10, .092), (.04, .022, .10), .012, .010, k=.01).ell((.04, .012, .115), (.013, .012, .026), k=.008); B.mirror(n); V, F = B.mesh(.0025, 5600, .003, 50)
    def col(P, N, n):
        x, y, z = P.T; c = mix(hx('#6f5439'), hx('#a88a62'), n * 1.3 - .15); c = mix(c, hx('#3b2d21'), ss(.5, .75, noise(P, 45, 3, 4)) * .55 * ss(-.2, .5, N[:, 1])); c = mix(c, hx('#e3d8c2'), ss(-.2, -.75, N[:, 1]) * ss(.06, .1, y) * .9); c = mix(c, hx('#a37d50'), ss(.10, .04, y) * .6); e = np.linalg.norm(np.stack([np.abs(x) - .034, y - .328, z - .222], 1), axis=1); return mix(c, hx('#dccaa6'), ss(.026, .017, e) * .7)
    m = fur(col, 900, .018, shag=.35); b.eyes(V, .328, .222, .0105, eye_('#4a2c10', .06)); b.ear((.018, .348, .20), (.050, .478, .165), .021, (.35, .15, 1), fur(lambda P, N, n: mix(mix(hx('#7d6041'), hx('#c9a98a'), ss(.1, .6, N[:, 2])), hx('#15100c'), ss(.445, .462, P[:, 1])), 620, .02), thick=.003, n=10)
    b.P.append(ball((0, .235, -.255), (.026, .034, .026), fur(lambda P, N, n: mix(hx('#f1ece0'), hx('#2c221a'), ss(.25, .262, P[:, 1])), 500, .02), bone='Tail')); b.P.append(ball((0, .305, .302), (.006, .005, .004), 'nose', res=1, bone='Head', keep=0))
    for sd, S in ((1, 'L'), (-1, 'R')):
        for w in range(3): b.P.append(tube([(sd * .014, .297 - w * .003, .285), (sd * .04, .300 - w * .010, .288), (sd * .062, .295 - w * .016, .275)], [.0007, .0006, .0003], eye_('#d8cdb8', .5), sides=3, n=3, prism=False, bone='Head', keep=0))
        for k, pts in (('F', [(.04, .17, .09), (.04, .09, .09), (.04, 0, .115)]), ('H', [(.062, .19, -.09), (.066, .095, -.17), (.066, 0, -.10)])):
            p = [(sd * x, y, z) for x, y, z in pts]; b.low.append(tube(p, [.024, .016, .015], None, sides=4, n=3, prism=False, bone=[f'Leg.{k}{S}.U', f'Leg.{k}{S}.L'])); b.T[f'Leg.{k}{S}.U'] = (p[0], p[1], .02 if k == 'F' else .035); b.T[f'Leg.{k}{S}.L'] = (p[1], p[2], .0)
    b.T.update({'Spine': ((0, .21, -.15), (0, .21, .06), .05), 'Neck': ((0, .235, .10), (0, .29, .17), .03), 'Head': ((0, .315, .20), (0, .30, .28), .025), 'Tail': ((0, .23, -.24), (0, .25, -.27))}); b.done(V, F, m, flowq(V, .1, (.1, (0, -.7, -.7)), .19), (7500, 2300, 700, 220))


def canine(name, col, scale, wild):
    b = Beast(name); B = b.B; h = b.h
    if wild: # bone jackal: rangy, ribs showing, big ears
        B.ell((0, .455, .11), (.072, .115, .17), k=.05).ell((0, .47, -.08), (.062, .080, .18), k=.06).ell((0, .46, -.20), (.068, .085, .11), k=.05).chain([(0, .545, .12), (0, .525, -.05), (0, .53, -.22)], [.02] * 3, k=.03).cone((0, .48, .18), (0, .605, .305), .066, .046, k=.05)
        B.ell((0, .635, .345), (.047, .046, .062), k=.03).cone((0, .625, .38), (0, .595, .495), .030, .017, k=.03).cone((0, .60, .37), (0, .578, .48), .024, .013, k=.015)
        for s in (1, -1):
            for i in range(6): z = .17 - i * .043; B.chain([(s * .035, .54, z + .01), (s * .070, .47, z), (s * .05, .385, z + .03)], [.006, .007, .005], k=.012)
        b.legs((.052, .032, .020, .0145, .013), (.058, .038, .020, .0145, .013), ('paw', .024)); tail = [(0, .45, -.29), (0, .40, -.40), (0, .33, -.50), (0, .27, -.57)]; tr = [.022, .036, .040, .008]; ey = (.645, .385, .0085)
    else:
        B.ell((0, .395, .11), (.080, .112, .17), k=.05).ell((0, .395, -.08), (.072, .092, .18), k=.06).ell((0, .395, -.17), (.076, .092, .11), k=.05).cone((0, .43, .17), (0, .54, .30), .072, .052, k=.05).ell((0, .33, .20), (.045, .06, .05), k=.04)
        B.ell((0, .565, .335), (.053, .053, .064), k=.03).cone((0, .55, .37), (0, .525, .475), .034, .024, k=.03).cone((0, .53, .37), (0, .508, .465), .026, .018, k=.015)
        b.legs((.056, .036, .024, .018, .017), (.064, .042, .024, .018, .017), ('paw', .027)); tail = [(0, .435, -.255), (0, .49, -.36), (0, .56, -.44), (0, .61, -.47)]; tr = [.020, .030, .034, .006]; ey = (.575, .385, .0095)
    V, F = B.mesh(.0032, 6000, .004, 40); m = fur(col, 700, .028, shag=.6)
    b.eyes(V, ey[0], ey[1], ey[2], eye_('#a4742a' if wild else '#3a2010', .08)); nzp = (0, .600, .507) if wild else (0, .533, .494); b.P.append(ball(nzp, (.011, .009, .009), 'nose', res=2, bone='Head', keep=1)); b.P.append(tube(tail, tr, m, sides=9, n=12, lump=.16, bone=['Tail'], seed=3))
    if wild: b.ear((.030, .672, .33), (.062, .795, .315), .031, (.25, .1, 1), m, .9)
    else: b.ear((.040, .608, .325), (.098, .565, .345), .030, (.6, .5, .5), m, .5, thick=.007)
    if wild:  # teeth
        for s in (1, -1):
            for z, l in ((.482, .014), (.462, .007), (.448, .006)): b.P.append(tube([(s * .0125, .594, z), (s * .014, .594 - l, z)], [.0032, .0005], bone_('#e8dcbd', '#b7a173'), sides=5, n=2, prism=False, bone='Head', keep=0))
    if not wild: b.P.append(tube([(.055 * np.cos(a), .497 + .022 * np.sin(a) * .9 + .0, .255 + .0 - .045 * np.sin(a)) for a in np.linspace(0, 2 * np.pi, 15)[:-1]], .007, 'leather', sides=6, closed=True, bone='Neck', keep=1))
    yb = .47 if wild else .395
    b.T.update({'Spine': ((0, yb, -.2), (0, yb, .15), .05), 'Neck': ((0, yb + .04, .19), (0, h['Head'][1] - .02, h['Head'][2] - .02), .035), 'Head': ((0, h['Head'][1] + .02, h['Head'][2] + .03), nzp, .02), 'Tail': (tail[0], tail[-1], .02)}); b.done(V, F, m, flowq(V, .26, (.17, (0, -.75, -.65)), h['Head'][2] + .01), (8200, 2600, 850, 260))


def jackal_col(P, N, n):
    x, y, z = P.T; c = mix(hx('#7c6145'), hx('#b19067'), n * 1.2 - .1); c = mix(c, hx('#2f2620'), ss(.47, .54, y) * ss(.33, .2, z) * ss(.35, .7, noise(P, 18, 3, 6) + .15) * .85); c = mix(c, hx('#d9c8a6'), ss(-.3, -.8, N[:, 1]) * .8); c = mix(c, hx('#5c3f2a'), ss(.22, .08, y) * .7); c = mix(c, hx('#e0d2b4'), ss(.37, .45, z) * ss(.61, .59, y) * .9); return mix(c, hx('#1d1612'), ss(-.48, -.53, z))
def dog_col(P, N, n):
    x, y, z = P.T; c = mix(hx('#8a6238'), hx('#b98d5a'), n * 1.2 - .1); sad = ss(.40, .47, y + (n - .5) * .06) * ss(.24, .16, z); c = mix(c, hx('#4b3320'), sad * .75); w = np.maximum.reduce([ss(.13, .09, y + (n - .5) * .03), ss(.0, -.6, N[:, 1]) * ss(.37, .33, y), ss(.19, .23, z) * ss(.47, .42, y), ss(.565, .59, y) * ss(-.40, -.44, z), ss(.415, .45, z), ss(.013, .006, np.abs(x)) * ss(.36, .39, z)]); return mix(c, hx('#e9e0cd'), w)


ALL = dict(goat=goat, boar=boar, hare=hare, jackal=lambda: canine('jackal', jackal_col, 1, True), dog=lambda: canine('dog', dog_col, 1, False))
if __name__ == '__main__':
    for a in sys.argv[1:] or ALL: ALL[a]()
