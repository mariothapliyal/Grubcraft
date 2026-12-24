"""Caravan: a skeleton dray horse under a pall in its owner's colour, drawing a black-lacquered merchant's wagon."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from mach import *; from horse_bones import horse
U = Unit('Caravan', 'concord/caravan/caravan.glb', budget=(34000, 10500, 2700, 900)); U.ext = .02
B = 'Cart'; W, Y0, Y1, Z0, Z1 = .50, .98, 1.42, -4.05, -1.20; O = (0, 1, 0); L = Z1 - Z0; ZM = (Z0 + Z1) / 2
if not os.environ.get('NOHORSE'): horse(U)
# frame, floor, sides that flare a little
for s in (1, -1): beam(U, f'Sill{s}', (s * .34, .88, Z0 + .02), (s * .34, .88, Z1 + .10), .10, .13, 'wood_dark', B)
for i, z in enumerate((-3.9, -3.2, -1.85, -1.3)): beam(U, f'Bol{i}', (-.46, .80 if i in (1, 2) else .88, z), (.46, .80 if i in (1, 2) else .88, z), .12, .12, 'wood_dark', B, far=False)
for z in (-1.85, -3.2): t = tube([(-.60, .62, z), (.60, .62, z)], .042, 10); q = tube([(-.6, .62, z), (.6, .62, z)], .045, 4); U.add(f'Axle{z}', t, 'blackiron', B, low=tube([(-.6, .62, z), (.6, .62, z)], .042, 6), g2=(f'Axle{z}', 'mesh', q), g3=('drop',)); beam(U, f'Spring{z}', (-.40, .72, z), (.40, .72, z), .09, .14, 'wood_dark', B, far=False)
m = box((0, .965, ZM), (2 * W, .05, L)); slab(U, 'Floor', planks((0, .965, Z0), (0, .965, Z1), (1, 0, 0), 2 * W, 6, .045, O, seed=1), m, B)
for s in (1, -1):
    up = nz(A3(s * .13, 1, 0)); n = nz(A3(s, -.13, 0)); a, b = A3(s * (W + .03), (Y0 + Y1) / 2, Z0), A3(s * (W + .03), (Y0 + Y1) / 2, Z1); h = Y1 - Y0; hi = planks(a, b, up, h, 3, .045, n, seed=3 + s, mat='lacquer', nails=False)
    zz = np.linspace(Z0 + .08, Z1 - .08, 7); hi += [(join(*[obox(A3(0, 0, z) + a * [1, 1, 0] - up * h * .5 + n * .026, A3(0, 0, z) + a * [1, 1, 0] + up * h * .5 + n * .026, .05, .016, n) for z in zz]), 'blackiron', [BV(.004)]), (rivets([A3(0, 0, z) + a * [1, 1, 0] + up * v + n * .034 for z in zz for v in (-.15, 0, .15)], n, .012), 'gilt'), (obox(a - up * (h / 2 - .02) + n * .026, b - up * (h / 2 - .02) + n * .026, .012, .035, up), 'gilt', [BV(.004)])]
    hi += [(tally(A3(0, 0, (zz[k] + zz[k + 1]) / 2) + a * [1, 1, 0] + n * .025, (0, 0, -s), up, .17, 5 - k % 2, .015, .005, seed=k), 'tally') for k in (1, 4)]
    slab(U, f'Side{s}', hi, obox(a, b, h, .06, n), B, dens=1.25); r = A3(s * (W + .095), Y1 + .015, 0); beam(U, f'Rail{s}', r + [0, 0, Z0 - .03], r + [0, 0, Z1 + .03], .085, .06, 'lacquer', B, extra=[(obox(r + [s * .044, 0, Z0], r + [s * .044, 0, Z1], .012, .03), 'gilt', [BV(.003)]), (obox(r + [0, .032, Z0], r + [0, .032, Z1], .03, .008), 'gilt', [BV(.002)])]); hem(U, f'Hem{s}', r + [s * .052, -.045, Z0 + .02], r + [s * .052, -.045, Z1 - .02], .20, 13, (s, 0, 0), B, wave=.010, tri=260, seed=s + 1, trim=False)
    tag(U, f'Tag{s}', A3(s * (W + .075), 1.18, -2.52), ry(90 * s), B, 1.5)
for e, z in ((-1, Z0), (1, Z1)):
    hh = .44 if e < 0 else .52; a, b = A3(-W - .02, Y0 + hh / 2, z), A3(W + .02, Y0 + hh / 2, z); hi = planks(a, b, O, hh, 3, .045, (0, 0, e), seed=8 + e, mat='lacquer', nails=False) + [(join(*[box((x, Y0 + hh / 2, z + e * .027), (.05, hh, .014)) for x in (-.40, .40)]), 'blackiron', [BV(.004)])]
    if e < 0: hi += [(tally((0, Y0 + .24, z - .026), (-1, 0, 0), O, .24, 5, .02, .006), 'tally')]
    slab(U, f'End{e}', hi, obox(a, b, hh, .06, (0, 0, e)), B, dens=1.2)
skull(U, 'TailSkull', (.30, 1.22, Z0 - .07), ry(180), .62, B, tri=420, far=False)
# driver's bench and its back
b = box((0, 1.44, -1.44), (.98, .05, .32)); slab(U, 'Seat', [(b, 'wood_dark', [BV(.012)]), (box((0, 1.475, -1.44), (.90, .03, .28)), 'team', [BV(.012)])], b, B); b = obox((0, 1.46, -1.62), (0, 1.80, -1.68), .92, .04, (0, 0, 1)); slab(U, 'SeatBack', [(b, 'lacquer', [BV(.012)]), (obox((0, 1.52, -1.608), (0, 1.74, -1.647), .70, .012, (0, 0, 1)), 'leather_dark', [BV(.02, 3)]), (rivets([(x, 1.50 + .26 * k, -1.608 - .046 * k) for x in np.linspace(-.36, .36, 9) for k in (0, 1)], (0, .1, 1), .010), 'gilt')], b, B); b = obox((0, 1.02, -1.16), (0, 1.22, -.98), .86, .03, (0, .7, .7)); slab(U, 'Foot', planks((-.43, 1.12, -1.07), (.43, 1.12, -1.07), (0, .2, .18), .27, 2, .03, (0, .67, .74), seed=5), b, B, far=False)
# load: strongboxes, coins, casks, ledgers, a coffin of silver
def strongbox(n, c, sz, turn, seed=0):
    R = ry(turn); w, h, d = sz; f = lambda q: tf(q, R, c); hi = [(f(box((0, 0, 0), sz)), 'lacquer', [BV(.012)]), (f(box((0, h * .22, 0), (w + .008, .010, d + .008))), 'void'), (f(join(*[box((x, 0, 0), (.05, h + .018, d + .018)) for x in (-w * .34, w * .34)])), 'iron', [BV(.005)]), (f(join(*[box((a * w / 2, b_ * h / 2, e * d / 2), (.07, .07, .07)) for a in (-1, 1) for b_ in (-1, 1) for e in (-1, 1)])), 'gilt', [BV(.012)]), (f(box((0, h * .12, d / 2 + .004), (.10, .12, .016))), 'gilt', [BV(.005)]), (f(box((0, h * .10, d / 2 + .013), (.014, .04, .004))), 'void')]
    slab(U, n, hi, f(box((0, 0, 0), (w + .01, h + .01, d + .01))), B, dens=1.2)
strongbox('Box1', (.17, 1.22, -2.0), (.56, .44, .40), 4); strongbox('Box2', (.10, 1.58, -2.02), (.44, .28, .32), -9); strongbox('Box3', (-.31, 1.13, -1.95), (.30, .28, .46), 86); strongbox('Box4', (-.22, 1.14, -2.42), (.40, .30, .30), 12)
def cask(n, c, r, h, tilt=np.eye(3)):
    pr = [(.0, -h / 2 + .02), (r * .80, -h / 2 + .02), (r * .82, -h / 2), (r * .86, -h / 2), (r * .97, -h * .22), (r, 0), (r * .97, h * .22), (r * .86, h / 2), (r * .82, h / 2), (r * .80, h / 2 - .02), (0, h / 2 - .02)]; st = [loft([[(rr * k * np.sin(t), y, rr * k * np.cos(t)) for k, t in ((1, q0), (1, (q0 + q1) / 2), (1, q1), (.9, q1), (.9, q0))] for rr, y in pr[3:8]]) for q0, q1 in [(2 * np.pi * i / 16 + .012, 2 * np.pi * (i + 1) / 16 - .012) for i in range(16)]]
    hi = [(tf(join(*st), tilt, c), 'wood', []), (lath(pr, 24, c, tilt), 'wood_dark')] + [(join(*[tf(ring((0, y, 0), k * r, .010, O, 28, 6, (1, 1)), tilt, c) for y, k in ((-h * .38, .905), (-h * .16, .985), (h * .16, .985), (h * .38, .905))]), 'iron')]; q = [(0, -h / 2), (r * .87, -h / 2), (r * 1.01, 0), (r * .87, h / 2), (0, h / 2)]; U.add(n, hi, '', B, low=lath([(0, -h / 2 + .02), (r * .87, -h / 2), (r * .98, -h * .2), (r * .98, h * .2), (r * .87, h / 2), (0, h / 2 - .02)], 12, c, tilt), g1=(n, 'mesh', lath(q, 8, c, tilt)), g2=(n, 'mesh', lath(q, 5, c, tilt)), g3=('drop',), dens=1.0)
cask('Cask1', (.27, 1.24, -2.52), .19, .46); cask('Cask2', (-.27, 1.24, -2.80), .19, .46)
r = np.random.default_rng(3)
for i, (x, z, k) in enumerate(((.25, -2.92, 1.0), (.10, -3.20, 1.1), (-.27, -3.20, .95))):
    V, F = ball((0, 0, 0), 1, 26, 18); V = V * [.19 * k, .17 * k, .20 * k]; V[:, 1] = np.where(V[:, 1] < -.10, -.10, V[:, 1]); V = V * (1 + .10 * fbm(V, 7, 3, i)[:, None]); nk = tube([(0, .13 * k, 0), (.01, .19 * k, 0), (.02, .22 * k, .01), (.05, .27 * k, .02)], [.07, .032, .035, .07], 14); g = (f'Sack{i}', 'mesh', ball((x, 1.09, z), .185 * k, 6, 4, (1, .9, 1))); U.add(f'Sack{i}', [(tf((V, F), ry(i * 50), (x, 1.10, z)), 'linen', []), (tf(nk, ry(i * 50), (x, 1.10, z)), 'linen'), (tf(ring((.012, .195 * k, 0), .036, .010, O, 16, 6), ry(i * 50), (x, 1.10, z)), 'rope')], '', B, tri=190, g2=g, g3=('drop',), dens=.9)
lid(U, 'Coffin', (.0, 1.30, -3.62), (1, 0, 0), (0, 0, -1), .78, .36, .05, B, marks=1, plate=True); cb = tf(layers(COF(.78, .36), [(1, -.28), (1, 0)]), np.stack([[1, 0, 0], [0, 0, -1], [0, 1, 0]], 1), (0, 1.30, -3.62)); slab(U, 'CoffinBox', [(cb, 'lacquer', [BV(.008)])], cb, B, far=False)
for i in range(3): props.ledger(U, A3(-.02 + .02 * i, 1.74 + .062 * i, -2.02), ry(20 - 25 * i) @ rx(-90), B, name=f'Ledg{i}')
for p in U.parts:
    if p['name'].startswith('Ledg'): p['g2'] = p['g3'] = ('drop',)
# bowed cover over the back: hoops of rib bone, patched linen, hem in the owner's colour
def hoop(z, k=1.0, n=21): a = np.linspace(-1, 1, n); return np.array([(W * 1.16 * k * np.sin(q * np.pi / 2), 1.44 + .56 * k * np.cos(q * np.pi / 2) ** .8, z) for q in a])
ZA, ZB = -2.72, -4.02
for i, z in enumerate((ZA, -3.15, -3.6, ZB)): c = hoop(z, .985); U.add(f'Hoop{i}', [(tube(c, .022, 10), 'bone')], '', B, low=tube(c[::3], .022, 5), g2=('drop',), g3=('drop',), dens=.6)
sg = lambda v: 1 - .055 * abs(np.sin(v * 3 * np.pi)) ; G = np.array([[p * [1, 1, 1] + A3(0, .006 * np.sin(v * 40 + k), .03 * np.sin(k * .8) * (v in (0, 1))) for k, p in enumerate(hoop(ZA + .05 + (ZB - ZA - .1) * v, sg(v), 29))] for v in np.linspace(0, 1, 34)]); V, F = grid(G); F = F if np.cross(V[F[14][1]] - V[F[14][0]], V[F[14][2]] - V[F[14][0]])[1] > 0 else [f[::-1] for f in F]
def cov(n, t=.012): zs = (ZA + .05, ZB - .05); V, F = grid(np.array([hoop(z, k, n) for z, k in ((zs[0], 1), (sum(zs) / 2, .97), (zs[1], 1))])); F = F if np.cross(V[F[n // 2][1]] - V[F[n // 2][0]], V[F[n // 2][2]] - V[F[n // 2][0]])[1] > 0 else [f[::-1] for f in F]; k = len(V); return np.concatenate([V, (V - [0, 1.44, 0]) * [.975, .975, 1] + [0, 1.44, 0]]), F + [tuple(i + k for i in f[::-1]) for f in F]
U.add('Cover', (V, F), 'shroud', B, 520, sheet=True, th=.010, g1=('Cover', 'mesh', cov(11)), g2=('Cover', 'mesh', cov(7)), g3=('Cover', 'mesh', cov(5)), dens=1.3)
P2 = np.array([[p + nz(p - [0, 1.44, p[2]]) * .012 + A3(0, 0, -.02 * np.sin(k * 1.9) * v) for k, p in enumerate(hoop(ZA + .06 - .20 * v, 1.0, 41))] for v in np.linspace(0, 1, 7)]); V, F = grid(P2); F = F if np.cross(V[F[20][1]] - V[F[20][0]], V[F[20][2]] - V[F[20][0]])[1] > 0 else [f[::-1] for f in F]; U.add('CoverBand', (V, F), 'team', B, 160, sheet=True, th=.006, g2=('Cover', 'mesh', None), g3=('Cover', 'mesh', None), dens=1.0)
# lamps on iron crooks at the front, pennon at the back
for s in (1, -1): c = bez([(s * .56, 1.36, -1.22), (s * .56, 1.95, -1.22), (s * .56, 2.10, -1.16), (s * .56, 2.12, -1.06), (s * .56, 2.06, -.99)], 20); U.add(f'Crook{s}', [(tube(c, .017, 10), 'blackiron')], '', B, low=tube(c[::3], .017, 5), g1=(f'Crook{s}', 'mesh', tube(c[[0, 10, 15, 19]], .018, 3)), g2=(f'Crook{s}', 'mesh', tube(c[[0, 11, 19]], .019, 3)), g3=(f'Crook{s}', 'mesh', tube(c[[0, 11, 19]], .019, 3))); lantern(U, f'Lamp{s}', (s * .56, 2.05, -.99), B, 1.7)
p = A3(-.60, 0, -3.95); tb = lambda n: tube([p + [0, 1.10, 0], p + [0, 2.98, 0]], .018, n); U.add('Pole', [(tb(10), 'blackiron'), (ball(p + [0, 2.985, 0], .030), 'gilt')], '', B, low=tb(5), g1=('Pole', 'mesh', tb(3)), g2=('Pole', 'mesh', tb(3)), g3=('Pole', 'mesh', tb(3))); flag(U, 'Pennon', p + [0, 2.76, 0], (.10, 0, -1), .72, .36, B, seed=5)
# shafts to the collar, traces and reins
for s in (1, -1):
    c = bez([(s * .30, .90, -1.10), (s * .36, .96, -.75), (s * .37, 1.00, -.1), (s * .31, 1.02, .50)], 16); w = lambda V: U.w(Cart=1 - .0 * V[:, 0]); U.add(f'Shaft{s}', [(tube(c, np.linspace(.034, .024, 16), 12), 'wood_dark'), (join(*[ring(c[i], .034, .008, c[i + 1] - c[i], 16, 6) for i in (2, 8, 14)]), 'iron')], '', B, low=tube(c[::3], np.linspace(.035, .024, 6), 6), g1=(f'Shaft{s}', 'mesh', tube(c[::5], .03, 4)), g2=(f'Shaft{s}', 'mesh', tube(c[::5], .03, 3)), g3=(f'Shaft{s}', 'mesh', tube(c[[0, 6, 15]], .03, 3)))
    a, b = A3(s * .065, 1.485, 1.18), A3(s * .16, 1.50, -1.30); q = sag(a, b, .10, 16); q[3:9, 0] += s * np.sin(np.linspace(0, np.pi, 6)) * .07; q[4:14, 1] = np.maximum(q[4:14, 1], 1.43); rw = lambda V: U.w(H_Head=smooth(V[:, 2], .75, 1.15), H_Spine2=np.minimum(1 - smooth(V[:, 2], .75, 1.15), smooth(V[:, 2], -.3, .2)), Cart=1 - smooth(V[:, 2], -.3, .2)); rb = lambda n: tube(q if n > 3 else q[::3], .009, n, (False, False), flat=.5); U.add(f'Rein{s}', [(rb(8), 'leather')], '', rw, low=rb(4), g1=(f'Rein{s}', 'mesh', rb(3)), g2=('drop',), g3=('drop',), dens=.6)
for n, s, z in (('0.L', 1, -1.85), ('0.R', -1, -1.85), ('1.L', 1, -3.2), ('1.R', -1, -3.2)): wheel(U, f'W{n}', (s * .645, .62, z), .615, f'Wheel{n}', s, spokes=12, w=.075, hub=.105, seg=22)
U.build('/tmp/cc/out/caravan')
import ground_fall; ground_fall.patch('/tmp/cc/out/caravan/caravan_lod0.glb')
