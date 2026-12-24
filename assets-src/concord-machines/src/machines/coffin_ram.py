"""Coffin Ram: a roof of black coffin lids over a chain-slung beam headed by a cast bronze padlock, walked by a skeleton crew."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from mach import *
U = Unit('Coffin Ram', 'siege/concord/coffin-ram/coffin-ram.glb', budget=(30000, 10500, 2600, 760)); U.ext = .03
EY, RY, HX, HZ, PX, PL = 2.05, 3.0, 1.05, 2.1, .9, 1.06; SL = np.hypot(HX, RY - EY)
up = {s: nz(A3(-s * HX, RY - EY, 0)) for s in (1, -1)}; nr = {s: nz(A3(s * (RY - EY), HX, 0)) for s in (1, -1)}
P = lambda s, u, z=0, l=0: A3(s * HX, EY, z) + up[s] * u + nr[s] * l
# roof: boarded deck, three rows of lids a side, lashed thigh bones and a runner on the ridge
for s in (1, -1):
    m = obox(P(s, -.03, 0, -.035), P(s, SL + .02, 0, -.035), 2 * HZ + .1, .07, nr[s]); slab(U, f'Deck{s}', planks(P(s, SL / 2, -HZ - .05, -.035), P(s, SL / 2, HZ + .05, -.035), up[s], SL + .05, 7, .065, nr[s], seed=s + 3), m)
    k = 0
    for r, u in enumerate((.25, .69, 1.10)):
        for j, z in enumerate((-1.42, 0, 1.42)):
            fl = 1 if (r + j + (s > 0)) % 2 else -1; Y = A3(0, 0, fl); X = np.cross(Y, nr[s]); w = RNG.uniform(-1, 1, 2); Y = nz(Y + up[s] * w[0] * .035); X = np.cross(Y, nr[s]); lid(U, f'Lid{s}{r}{j}', P(s, u, z + w[1] * .02, .008 + .024 * r), X, Y, 1.50, .66 if r < 2 else .60, .075, marks=(2, 0, 1)[(k + (s > 0)) % 3], plate=(k + (s > 0)) % 3 == 1, seed=k + 9 * (s > 0), far=r < 2 and j != 1 or r == 1); k += 1
for i, x in enumerate((-.10, .10)):
    for e in (1, -1): femur(U, f'Ridge{i}{e}', (x, RY + .07, e * (HZ + .22)), (x * .9, RY + .06, -e * .04), .047, tri=170, far=i == 0, roll=90 * i)
for z in (-1.75, -.02, 1.75): lash(U, f'RidgeLash{z}', (0, RY + .06, z), (0, 0, 1), .155, .12)
for e in (1, -1):
    zz = np.linspace(.18, 1.60, 18) * e; a = np.linspace(-1, 1, 21); V, F = grid(np.array([[(np.sign(x) * min(abs(x) * .47, 9) + 0 * z, RY + .175 - .02 - (abs(x) * .47) ** 1.0 * (.92 if abs(x) > .15 else .5) + .045 * (abs(x) > .3) + .012 * np.sin(z * 9 + x * 5) + .012 * np.sin(x * 14), z + .05 * np.sin(x * 9) * abs(x)) for x in a] for z in zz])); F = F if np.cross(V[F[180][1]] - V[F[180][0]], V[F[180][2]] - V[F[180][0]])[1] > 0 else [f[::-1] for f in F]
    q = tf(join(obox((.24, RY - .07, .18 * e), (.24, RY - .07, 1.6 * e), .56, .30, (0, 1, 0)))); lo = loft([[(x, y, z) for x, y in ((-.47, RY - .24), (0, RY + .17), (.47, RY - .24), (0, RY - .2))] for z in (.18 * e, 1.6 * e)]); U.add(f'Runner{e}', (V, F), 'team', 'Hull', 330, sheet=True, th=.008, g1=None, g2=(f'Runner{e}', 'mesh', lo), g3=(f'Runner{e}', 'mesh', lo))
# gables: boards, team pennant cloth, skull with lit eyes, gilt barge boards
for e in (1, -1):
    tri_ = lambda k, z0, z1: loft([[(-HX * k, EY - .02, z), (HX * k, EY - .02, z), (0, EY + (RY - EY) * k, z)] for z in (z0, z1)]); zb = e * (HZ - .02); bd = []
    for i in range(9): x0, x1 = -HX + i * 2 * HX / 9 + .004, -HX + (i + 1) * 2 * HX / 9 - .004; h = lambda x: EY + (RY - EY) * (1 - abs(x) / HX); bd.append(loft([[(x0, EY, z), (x1, EY, z), (x1, h(x1), z), (x0, h(x0), z)] for z in (zb - .03, zb + .03)]))
    slab(U, f'Gable{e}', [(join(*bd), 'plank', [BV(.006)]), (tally((-.62, EY + .14, zb + e * .034), (e, 0, 0), (0, 1, 0), .17, 5, .016), 'tally'), (tally((.62, EY + .14, zb + e * .034), (e, 0, 0), (0, 1, 0), .17, 4, .016, seed=3), 'tally')], tri_(1, zb - .03, zb + .03))
    for s in (1, -1): a, b = A3(s * (HX + .10), EY - .10, e * (HZ + .10)), A3(-s * .02, RY + .02, e * (HZ + .10)); o = (0, 0, e); beam(U, f'Barge{e}{s}', a, b, .15, .07, up=o, extra=[(obox(a + A3(0, 0, e * .035), b + A3(0, 0, e * .035), .05, .012, o), 'gilt', [BV(.004)]), (rivets(line(a + (b - a) * .05 + A3(0, .045, e * .036), a + (b - a) * .95 + A3(0, .045, e * .036), 9), o, .012), 'iron')])
    skull(U, f'GSkull{e}', (0, 2.45, e * (HZ + .10)), ry(0 if e > 0 else 180), 1.55, tri=1000 if e > 0 else 600)
# eave beams, team hem, posts of bone, wall plates and side boards
for s in (1, -1):
    x = s * (HX + .02); beam(U, f'Eave{s}', (x, EY - .06, -HZ - .05), (x, EY - .06, HZ + .05), .14, .15, extra=[(obox((x + s * .072, EY - .06, -HZ), (x + s * .072, EY - .06, HZ), .012, .05), 'gilt', [BV(.004)])]); hem(U, f'Hem{s}', (s * (HX + .10), EY - .13, -HZ), (s * (HX + .10), EY - .13, HZ), .42, 13, (s, 0, 0), seed=s + 2)
    x = s * PX; beam(U, f'Plate{s}', (x, PL, -HZ), (x, PL, HZ), .16, .16, extra=[(obox((x + s * .082, PL, -HZ + .02), (x + s * .082, PL, HZ - .02), .012, .045), 'gilt', [BV(.004)])])
    for i, z in enumerate((-1.95, -1.0, 0, 1.0, 1.95)): femur(U, f'Post{s}{i}', (x, 2.0, z), (x, PL + .05, z), .050, tri=170, roll=40 * i, far=i % 2 == 0); lash(U, f'PostLash{s}{i}', (x, PL + .13, z), (0, 1, 0), .075, .10)
    for i, (z0, z1) in enumerate(((-2.05, -.78), (-.72, .72), (.78, 2.05))):
        xo = s * (PX + .05); a, b = A3(xo, .75, z0), A3(xo, .75, z1); hi = planks(a, b, (0, 1, 0), .50, 4, .05, (s, 0, 0), seed=i + 5 * (s > 0)); st = [obox((xo + s * .03, .49, z), (xo + s * .03, 1.0, z), .07, .02, (s, 0, 0)) for z in (z0 + .12, z1 - .12)]; hi += [(join(*st), 'blackiron', [BV(.004)]), (rivets([A3(xo + s * .042, y, z) for z in (z0 + .12, z1 - .12) for y in (.56, .75, .94)], (s, 0, 0), .014), 'iron'), (tally((xo + s * .028, .76, (z0 + z1) / 2), (0, 0, -s), (0, 1, 0), .24, 5 - i % 2, .022, seed=i), 'tally')]
        slab(U, f'Side{s}{i}', hi, obox(a, b, .50, .055, (s, 0, 0)))
for e in (1, -1): beam(U, f'EndEave{e}', (-HX - .09, EY - .06, e * (HZ + .04)), (HX + .09, EY - .06, e * (HZ + .04)), .12, .15, extra=[(obox((-HX, EY - .06, e * (HZ + .102)), (HX, EY - .06, e * (HZ + .102)), .012, .05), 'gilt', [BV(.004)])]); hem(U, f'EHem{e}', (-HX * e, EY - .13, e * (HZ + .11)), (HX * e, EY - .13, e * (HZ + .11)), .34, 7, (0, 0, e), seed=7 + e)
for i, z in enumerate((-1.3, 0, 1.3)): beam(U, f'Tie{i}', (-PX, PL - .15, z), (PX, PL - .15, z), .12, .10, mat='wood_dark', far=False)
for i, z in enumerate((-.85, .85)): femur(U, f'Sling{i}', (-1.0, 2.52, z), (1.0, 2.52, z), .062, tri=220, far=False)
# the crew
for sf, sx in (('L', 1), ('R', -1)):
    for i, z in enumerate((1.55, .52, -.52, -1.55)):
        n = f'Leg{sf}{i}'; q = U.rig.P[n + '.Up'], U.rig.P[n + '.Lo']; crew_leg(U, n, q[0], q[1], (q[1][0], .095, z - .0), sx, n + '.Up', n + '.Lo'); V, F = bones('pelvis'); c = V.mean(0); U.add(n + 'Pel', tf((V - c, F), None, A3(sx * .60, 1.0, z - .02), 1.1), 'bone', 'Hull', 150, g2=('drop',), g3=('drop',), dens=.6)
# the ram: banded log on chains, cast padlock head
log_ = lambda n: tube([(0, 1.3, z) for z in np.linspace(-2.05, 2.45, 8)], [.17, .19, .195, .20, .20, .20, .205, .21], n); bands = join(*[ann((0, 0, 0), .19, .232, .11, 28) for _ in range(1)]); Rb = np.stack([[0, 0, 1], [0, 1, 0], [-1, 0, 0]], 1).T
zb = (-1.75, -.85, 0, .85, 1.65, 2.25); hi = [(log_(26), 'wood_dark')] + [(join(*[tf(bands, Rb, (0, 1.3, z)) for z in zb]), 'blackiron', [BV(.008)]), (join(*[dome((np.sin(a) * .232, 1.3 + np.cos(a) * .232, z), (np.sin(a), np.cos(a), 0), .016) for z in zb for a in np.arange(8) * np.pi / 4]), 'iron')]
U.add('Log', hi, '', 'Ram', low=log_(10), g1=('Log', 'mesh', tube([(0, 1.3, -2.05), (0, 1.3, 2.45)], .20, 8)), g2=('Log', 'mesh', tube([(0, 1.3, -2.05), (0, 1.3, 2.45)], .20, 6)), g3=('Log', 'mesh', tube([(0, 1.3, -2.05), (0, 1.3, 2.45)], .20, 4))); U.add('LogBands', [(join(*[tf(ann((0, 0, 0), .16, .238, .12, 28), Rb, (0, 1.3, z)) for z in zb]), 'blackiron', [BV(.010)])], '', 'Ram', low=join(*[tf(ann((0, 0, 0), .18, .238, .12, 10), Rb, (0, 1.3, z)) for z in zb]), g1=('LB', 'mesh', join(*[tf(ann((0, 0, 0), .18, .238, .12, 7), Rb, (0, 1.3, z)) for z in zb])), g2=('drop',), g3=('drop',))
U.add('Butt', [(fix(*tf(lathe([(.02, -.22), (.10, -.21), (.17, -.16), (.215, -.08), (.225, 0), (.225, .10), (.19, .11)], 30), rx(90), (0, 1.3, -2.02))), 'verdigris')], '', 'Ram', low=fix(*tf(lathe([(.01, -.22), (.17, -.16), (.225, -.02), (.225, .10), (.19, .11)], 10), rx(90), (0, 1.3, -2.02))), g2=('Log', 'mesh', None), g3=('Log', 'mesh', None))
c = A3(0, 1.32, 2.64); w, h, d = .78, .66, .50; f = c + [0, 0, d / 2]
esc = tf(lathe([(.0, .02), (.10, .02), (.125, .012), (.13, -.01)], 28), rx(90), f + [0, -.02, 0]); key = join(tf(lathe([(.0, .024), (.040, .024)], 18), rx(90), f + [0, .015, .0]), box(f + [0, -.075, .022], (.038, .15, .005)))
fr_ = join(*[box(f + [0, y, .006], (w - .05, .055, .03)) for y in (-h / 2 + .06, h / 2 - .06)], *[box(f + [x, 0, .006], (.055, h - .07, .03)) for x in (-w / 2 + .06, w / 2 - .06)])
sd = join(*[box(c + [s * (w / 2 + .004), 0, z], (.02, h - .06, .07)) for s in (1, -1) for z in (-.15, .15)])
hi = [(box(c, (w, h, d)), 'verdigris', [BV(.055, 4)]), (fr_, 'verdigris', [BV(.012)]), (sd, 'gilt', [BV(.008)]), (fix(*esc), 'gilt'), (key, 'void'), (rivets([f + [x * (w / 2 - .06), y * (h / 2 - .06), .026] for x in (-1, 1) for y in (-1, 0, 1)], (0, 0, 1), .028), 'gilt'), (rivets([c + [s * (w / 2 + .014), y, z] for s in (1, -1) for z in (-.15, .15) for y in (-.22, 0, .22)][:6], (1, 0, 0), .02), 'gilt'), (rivets([c + [s * (w / 2 + .014), y, z] for s in (1, -1) for z in (-.15, .15) for y in (-.22, 0, .22)][6:], (-1, 0, 0), .02), 'gilt')]
lob = modded(*box(c, (w, h, d)), [BV(.05, 2)])[:2]; U.add('Lock', hi, '', 'Ram', low=(lob[0], lob[1]), g1=('Lock', 'mesh', modded(*box(c, (w, h, d)), [BV(.045, 1)])[:2]), g2=('Lock', 'mesh', box(c, (w, h, d))), g3=('Lock', 'mesh', box(c, (w, h, d))), dens=1.4)
sh = lambda n, r=.058, k=17: tube(c + np.array([(-.22, .28, 0), (-.22, .36, 0)] + [(-.22 * np.cos(a), .40 + .24 * np.sin(a), 0) for a in np.linspace(0, np.pi, k - 4)] + [(.22, .36, 0), (.22, .28, 0)]), r, n)
U.add('Shackle', [(sh(20, .058, 34), 'gilt'), (join(*[tf(lathe([(.06, 0), (.085, .005), (.085, .04), (.06, .05)], 20), None, c + [s * .22, h / 2 - .005, 0]) for s in (1, -1)]), 'verdigris')], '', 'Ram', low=sh(8, .058, 12), g1=('Sh', 'mesh', sh(5, .06, 9)), g2=('Sh', 'mesh', sh(4, .06, 8)), g3=('Sh', 'mesh', box(c + [0, .49, 0], (.5, .30, .10))), dens=1.1)
for k, z in (('A', .85), ('B', -.85)):
    for s in (1, -1): chn(U, f'Chain{k}{s}', [(s * .42, 2.48, z), (s * .25, 1.40, z)], f'Chain{k}', .13, .020)
    U.add(f'Cradle{k}', [(tf(ann((0, 0, 0), .20, .27, .16, 28), Rb, (0, 1.3, z)), 'iron', [BV(.012)])], '', f'Chain{k}', low=tf(ann((0, 0, 0), .20, .27, .16, 10), Rb, (0, 1.3, z)), g2=('drop',), g3=('drop',))
for s in (1, -1):
    for e in (1, -1):
        p = A3(s * (HX + .16), EY - .02, e * (HZ + .12)); beam(U, f'Hook{s}{e}', (s * HX, EY + .0, e * (HZ + .02)), p, .035, .035, 'iron', far=False, bev=.006); lantern(U, f'Lamp{s}{e}', p - [0, .02, 0], s=2.0)
    tag(U, f'Tag{s}', A3(s * (PX + .085), .80, .45), ry(90 * s), 'Hull', 2.0)
U.build('/tmp/cc/out/coffin-ram')
