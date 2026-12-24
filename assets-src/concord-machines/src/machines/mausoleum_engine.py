"""Mausoleum Engine: a marble crypt on iron-shod wheels; bronze doors open on mint light and a horned bronze skull rams out."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from mach import *
mats.SPEC['marble'].update(base='#c9c4b4', dark='#918c7e', grime=('#4d4c38', .42), streak=.6)
U = Unit('Mausoleum Engine', 'concord/mausoleum-engine/mausoleum-engine.glb', budget=(30000, 9000, 2600, 760)); U.ext = .035
X, Y0, Y1, Z0, Z1 = .92, .98, 2.72, -1.85, 1.25; O = (0, 1, 0)
# chassis
for s in (1, -1): beam(U, f'Sole{s}', (s * .80, .84, -1.98), (s * .80, .84, 1.72), .20, .24, extra=[(obox((s * .905, .87, -1.95), (s * .905, .87, 1.70), .014, .05), 'gilt', [BV(.004)]), (rivets(line((s * .902, .77, -1.8), (s * .902, .77, 1.6), 12), (s, 0, 0), .016), 'iron')])
for i, z in enumerate((-1.9, -.5, .4, 1.62)): beam(U, f'Cross{i}', (-.72, .84, z), (.72, .84, z), .16, .20, 'wood_dark', far=i in (0, 3))
for z in (-1.0, .95): U.add(f'Axle{z}', tube([(-1.06, .6, z), (1.06, .6, z)], .055, 10), 'blackiron', 'Hull', low=tube([(-1.06, .6, z), (1.06, .6, z)], .055, 6), g3=('drop',), g2=(f'Axle{z}', 'mesh', tube([(-1.06, .6, z), (1.06, .6, z)], .06, 3)))
for z in (-1.0, .95):
    for s in (1, -1): beam(U, f'Block{z}{s}', (s * .80, .74, z - .16), (s * .80, .74, z + .16), .16, .30, 'blackiron', far=False)
fl = box((0, .965, -.28), (2 * X + .12, .07, 3.28)); slab(U, 'Plinth', [(fl, 'marble', [BV(.02)])], fl)
# walls: courses of stone, burial plaques in rows, pilasters
def plaque(c, Xd, w, h, k):
    Yd = A3(*O); Zd = np.cross(Xd, Yd); c = A3(*c); R = np.stack([Xd, Yd, Zd], 1); f = lambda p, q: tf(box(p, q), R, c); o = [(f((0, 0, .015), (w, h, .05)), 'stone', [BV(.012)]), (f((0, 0, .030), (w - .07, h - .07, .04)), 'marble', [BV(.010)])]
    if k % 3 == 0: o.append((tf(tally((0, 0, .053), (1, 0, 0), O, h * .5, 5, .014, .006, seed=k), R, c), 'ink'))
    else: o += [(f((0, h * .06, .052), (w * .52, h * .30, .014)), 'gilt', [BV(.004)]), (join(*[f((0, h * .06 + d, .060), (w * .38 * q, .008, .003)) for d, q in ((.035, 1), (0, .8), (-.035, .95))]), 'ink')]
    return o + [(rivets([(c + R @ A3(a * (w / 2 - .055), b * (h / 2 - .055), .05)) for a in (-1, 1) for b in (-1, 1)], Zd, .014), 'gilt')]
for s in (1, -1):
    Xd = A3(0, 0, -s); o = (s * X, Y0, Z1 if s > 0 else Z0); L = Z1 - Z0; hi = [(ashlar(o, Xd, O, L, Y1 - Y0, 7, .52, .03, seed=s + 1), 'marble', [BV(.012)]), (box((s * (X - .04), (Y0 + Y1) / 2, (Z0 + Z1) / 2), (.08, Y1 - Y0, L)), 'stone')]
    for i in range(5):
        for j in range(3):
            if i in (1, 3): continue
            hi += plaque((s * (X - .008), Y0 + .36 + j * .52, Z0 + .34 + i * .605), Xd, .50, .42, i + j * 2 + (s > 0))
    m = box((s * (X - .04), (Y0 + Y1) / 2, (Z0 + Z1) / 2), (.14, Y1 - Y0, L)); slab(U, f'Wall{s}', hi, m, dens=1.15)
    for i, z in enumerate((Z0 + .34 + .605, Z0 + .34 + 3 * .605)): hem(U, f'Drape{s}{i}', (s * (X + .055), Y1 - .10, z + .21 * s), (s * (X + .055), Y1 - .10, z - .21 * s), 1.35, 1, (s, 0, 0), point=.16, wave=.022, tri=110, seed=i + s); beam(U, f'Rod{s}{i}', (s * (X + .06), Y1 - .09, z - .27), (s * (X + .06), Y1 - .09, z + .27), .035, .035, 'gilt', far=False, bev=.008)
hi = [(ashlar((X, Y0, Z0), (-1, 0, 0), O, 2 * X, Y1 - Y0, 7, .46, .03, seed=8), 'marble', [BV(.012)]), (box((0, (Y0 + Y1) / 2, Z0 + .04), (2 * X, Y1 - Y0, .08)), 'stone')]
for i in (-1, 0, 1):
    for j in range(3): hi += plaque((i * .56, Y0 + .36 + j * .52, Z0 + .008), A3(-1, 0, 0), .48, .42, i + j * 2 + 5)
slab(U, 'WallB', hi, box((0, (Y0 + Y1) / 2, Z0 + .04), (2 * X + .06, Y1 - Y0, .14)), dens=1.1)
for s in (1, -1):
    x0, x1 = (.44, X) if s > 0 else (-X, -.44); slab(U, f'Front{s}', [(ashlar((x0, Y0, Z1 - .02), (1, 0, 0), O, .48, Y1 - Y0, 7, .48, .03, seed=11 + s), 'marble', [BV(.012)]), (box(((x0 + x1) / 2, (Y0 + Y1) / 2, Z1 - .07), (.48, Y1 - Y0, .10)), 'stone')], box(((x0 + x1) / 2, (Y0 + Y1) / 2, Z1 - .06), (.48, Y1 - Y0, .14)))
lb = box((0, 2.44, Z1 - .06), (.90, .58, .14)); slab(U, 'Lintel', [(lb, 'marble', [BV(.012)])], lb)
for s in (1, -1): b = box((s * .455, 1.56, Z1 + .02), (.07, 1.16, .07)); slab(U, f'Jamb{s}', [(b, 'verdigris', [BV(.015)])], b, far=False)
b = box((0, 2.17, Z1 + .03), (1.06, .09, .10)); slab(U, 'DoorHead', [(b, 'verdigris', [BV(.018)])], b, far=False)
for s in (1, -1):
    for z in (Z0 + .02, Z1 - .14): b = box((s * (X + .03), (Y0 + Y1) / 2, z), (.12, Y1 - Y0, .20)); slab(U, f'Pil{s}{z}', [(join(box((s * (X + .03), (Y0 + Y1) / 2, z), (.10, Y1 - Y0, .16)), box((s * (X + .03), Y0 + .09, z), (.13, .18, .20)), box((s * (X + .03), Y1 - .07, z), (.13, .14, .20))), 'marble', [BV(.012)])], b)
# inside: shelves of dead in mint light
bk = box((0, 1.60, .30), (1.70, 1.24, .05)); sh = [(box((0, 1.60, .30), (1.70, 1.24, .05)), 'mint_dim'), (join(*[box((0, y, .332), (1.0, .05, .05)) for y in (1.05, 1.42, 1.79, 2.16)], *[box((x, 1.6, .332), (.05, 1.2, .05)) for x in (-.42, 0, .42)]), 'void')]; slab(U, 'Inside', sh, bk, far=False, dens=.5)
b = box((0, 1.01, .80), (1.6, .03, .95)); slab(U, 'Floor', [(b, 'slate')], b, far=False, near=True, dens=.4)
# front columns, steps, cornice, pediment
col = [(.13, 0), (.13, .07), (.105, .09), (.115, .13), (.092, .17, 1), (.095, .8, 1), (.080, 1.46, 1), (.095, 1.49), (.085, 1.52), (.12, 1.58), (.14, 1.60), (.14, 1.66)]; cl = [(.13, 0), (.13, .08), (.094, .16), (.082, 1.47), (.135, 1.60), (.14, 1.66)]
for s in (1, -1): turned(U, f'Col{s}', col, (s * .83, 1.08, 1.46), 'marble', n=64, n0=16, n1=8, low=cl, flutes=16, dens=1.2); b = box((s * .83, 1.03, 1.46), (.30, .11, .30)); slab(U, f'ColB{s}', [(b, 'marble', [BV(.015)])], b, far=False)
b = box((0, .93, 1.50), (2.0, .10, .52)); slab(U, 'Porch', [(b, 'marble', [BV(.018)])], b); b = box((0, .80, 1.88), (1.30, .10, .30)); slab(U, 'Step1', [(b, 'marble', [BV(.018)])], b); b = box((0, .68, 2.08), (1.10, .10, .26)); slab(U, 'Step2', [(b, 'marble', [BV(.018)])], b)
ZC = (Z0 - .06 + 1.62) / 2; LC = 1.62 - Z0 + .06
b = box((0, 2.80, ZC), (2 * X + .22, .16, LC)); slab(U, 'Cornice', [(box((0, 2.76, ZC), (2 * X + .12, .10, LC - .1)), 'marble', [BV(.01)]), (box((0, 2.84, ZC), (2 * X + .22, .08, LC)), 'marble', [BV(.015)]), (join(*[box((s * (X + .114), 2.80, ZC), (.012, .03, LC - .02)) for s in (1, -1)], box((0, 2.80, 1.625), (2 * X + .2, .03, .012))), 'gilt', [BV(.003)]), (join(*[box((s * (X + .08), 2.75, z), (.06, .06, .05)) for s in (1, -1) for z in np.linspace(Z0 + .05, 1.5, 22)], *[box((x, 2.75, 1.59), (.05, .06, .06)) for x in np.linspace(-.95, .95, 13)]), 'marble', [BV(.006)])], b)
RX, EY, RY = 1.13, 2.88, 3.52
for e, z in ((1, 1.56), (-1, Z0 + .02)): g = lambda k, a, b: loft([[(-RX * .94 * k, EY - .02, q), (RX * .94 * k, EY - .02, q), (0, EY + (RY - EY - .04) * k, q)] for q in (a, b)]); slab(U, f'Ped{e}', [(g(1, z - .04, z + .04), 'marble', [BV(.01)])], g(1, z - .04, z + .04)); skull(U, f'PedSkull{e}', (0, 3.06, z + e * .07), ry(0 if e > 0 else 180), 1.35, tri=900); [femur(U, f'PedB{e}{q}', (q * .42, 2.94, z + e * .06), (-q * .16, 3.14, z + e * .05), .020, tri=70, far=False) for q in (1, -1)]
for e in (1,): hem(U, 'Valance', (-.70, 2.70, 1.60), (.70, 2.70, 1.60), .34, 5, (0, 0, 1), seed=4, tri=170)
# slate roof in two runs with an open bell cote between
S = {s: nz(A3(-s * RX, RY - EY, 0)) for s in (1, -1)}; SL = np.hypot(RX, RY - EY); N = {s: nz(A3(s * (RY - EY), RX, 0)) for s in (1, -1)}
for q, (za, zb) in enumerate(((.42, 1.70), (Z0 - .10, -.20))):
    for s in (1, -1):
        L = zb - za; o = A3(s * (RX + .03), EY - .02, zb if s > 0 else za); m = obox(o + A3(0, 0, -s * L / 2) + N[s] * .01, o + A3(0, 0, -s * L / 2) + S[s] * (SL + .04) + N[s] * .01, L, .06, N[s]); slab(U, f'Roof{q}{s}', [(slates(o + N[s] * .01, (0, 0, -s), S[s], L, SL + .02, 7, 9, seed=q + 3 * s + 4), 'slate', [BV(.004, 1)]), (m, 'slate')], m)
    r = lambda n: tube([(0, RY + .03, za - .01), (0, RY + .03, zb + .01)], .055, n); U.add(f'RidgeR{q}', [(r(16), 'verdigris'), (join(*[ring((0, RY + .03, z), .058, .012, (0, 0, 1), 16, 6) for z in np.linspace(za + .1, zb - .1, 4)]), 'verdigris')], '', 'Hull', low=r(7), g1=(f'RR{q}', 'mesh', r(5)), g2=(f'RR{q}', 'mesh', r(3)), g3=('drop',))
for e, z in ((1, .40), (-1, -.18)):       # cheeks of the bell cote: stone arches carrying a little copper roof
    w = .34; b = [box((s * .27, 3.28, z), (.13, .92, .10)) for s in (1, -1)] + [box((0, 3.70, z), (.67, .12, .12))]; slab(U, f'Cote{e}', [(join(*b), 'marble', [BV(.012)])], join(*b)); g = loft([[(-RX * .93, EY - .02, z + d), (RX * .93, EY - .02, z + d), (0, RY - .05, z + d)] for d in (-.03, .03)]); slab(U, f'CoteG{e}', [(g, 'stone')], g, far=True)
b = box((0, 2.90, .11), (2 * RX - .1, .05, .56)); slab(U, 'CoteFloor', [(b, 'slate', [BV(.01)])], b)
cap = [(.02, 0), (.02, .01)]; pyr = lambda a, y, h, z, d: loft([[(-a, y, z - d), (a, y, z - d), (a, y, z + d), (-a, y, z + d)], [(-a, y + .04, z - d), (a, y + .04, z - d), (a, y + .04, z + d), (-a, y + .04, z + d)], [(-.03, y + h, z - .03), (.03, y + h, z - .03), (.03, y + h, z + .03), (-.03, y + h, z + .03)]])
p = pyr(.42, 3.76, .28, .11, .40); slab(U, 'CoteRoof', [(p, 'verdigris', [BV(.012)]), (join(*[tube([(a * .42, 3.81, .11 + d * .40), (a * .03, 4.045, .11 + d * .03)], .014, 8) for a in (1, -1) for d in (1, -1)]), 'verdigris')], p)
turned(U, 'Spire', [(.07, 0), (.045, .03), (.03, .06), (.05, .09), (.05, .11), (.022, .14), (.012, .24), (.001, .30)], (0, 4.0, .11), 'gilt', low=[(.06, 0), (.03, .05), (.05, .10), (.02, .14), (.001, .30)], n0=7, n1=5)
turned(U, 'Bell', [(.015, 0), (.05, -.01), (.075, -.05), (.085, -.13), (.11, -.21), (.155, -.26), (.155, -.28), (.13, -.28), (.09, -.18), (.06, -.05), (.0, -.05)], (0, 3.46, .1), 'verdigris', 'Bell', n=32, n0=12, n1=8, low=[(.01, 0), (.07, -.03), (.09, -.15), (.155, -.27), (.12, -.27), (.05, -.06)]); beam(U, 'Yoke', (-.22, 3.49, .1), (.22, 3.49, .1), .06, .07, 'gilt', 'Bell', far=False)
urn = [(.07, 0), (.07, .03), (.035, .05), (.035, .08), (.085, .14), (.10, .21), (.085, .27), (.06, .29), (.095, .31), (.05, .35), (.03, .38), (.001, .41)]
for s in (1, -1):
    for z in (1.42, -1.62): turned(U, f'Urn{s}{z}', urn, (s * 1.0, 2.96, z), 'marble', n=24, n0=9, n1=6, far=False, low=[(.07, 0), (.035, .06), (.10, .20), (.06, .29), (.095, .31), (.001, .41)]); b = box((s * 1.0, 2.94, z), (.20, .10, .20)); slab(U, f'UrnB{s}{z}', [(b, 'marble', [BV(.01)])], b, far=False)
    p = A3(s * 1.10, 0, 1.52); U.add(f'Pole{s}', [(tube([p + [0, 2.70, 0], p + [0, 4.05, 0]], .020, 10), 'blackiron'), (ball(p + [0, 4.07, 0], .035), 'gilt')], '', 'Hull', low=tube([p + [0, 2.70, 0], p + [0, 4.09, 0]], .022, 5), g1=(f'Pole{s}', 'mesh', tube([p + [0, 2.70, 0], p + [0, 4.09, 0]], .024, 3)), g2=(f'Pole{s}', 'mesh', tube([p + [0, 2.70, 0], p + [0, 4.09, 0]], .024, 3)), g3=(f'Pole{s}', 'mesh', tube([p + [0, 2.70, 0], p + [0, 4.09, 0]], .024, 3))); flag(U, f'Flag{s}', p + [0, 3.82, 0], (s * .10, 0, -1), .72, .42, 'Hull', seed=3 + s)
    a = A3(s * .83, 2.38, 1.56); beam(U, f'Arm{s}', a, a + [0, 0, .22], .03, .03, 'iron', far=False, bev=.006); lantern(U, f'Lamp{s}', a + [0, -.02, .20], s=1.9)
    tag(U, f'Tag{s}', A3(s * .68, 1.62, Z1 + .02), ry(0), 'Hull', 1.6)
    chn(U, f'Tow{s}', sag((s * .42, .76, 1.85), (0, .52, 2.86), .06), 'Hull', .11, .018, 'rust'); lantern(U, f'LampB{s}', (s * (X + .12), 2.68, Z0 - .02), s=1.7, far=False)
hk = lambda n, k: tube([A3(.0, .50 + .13 * np.sin(t), 2.93 + .13 * np.cos(t)) for t in np.linspace(np.pi, np.pi + 5.0, k)], np.interp(np.linspace(0, 1, k), [0, .7, 1], [.026, .026, .006]), n); U.add('Hook', [(hk(12, 30), 'iron')], '', 'Hull', low=hk(6, 11), g2=(f'Hook', 'mesh', hk(3, 6)), g3=('drop',))
# doors: bronze leaves with gilt straps, chain and lock on the right leaf's edge
for s, bn in ((1, 'DoorL'), (-1, 'DoorR')):
    c = A3(s * .212, 1.55, 1.30); hi = [(box(c, (.415, 1.13, .05)), 'verdigris', [BV(.010)]), (join(*[box(c + [0, y, .026], (.34, h, .02)) for y, h in ((.36, .30), (0, .30), (-.36, .30))]), 'verdigris', [BV(.012)]), (join(*[box(c + [0, y, .032], (.41, .055, .022)) for y in (.19, -.19)], *[box(c + [0, y, -.030], (.38, .05, .02)) for y in (.4, 0, -.4)]), 'gilt', [BV(.006)]), (rivets([c + [x, y, .045] for x in (-.16, 0, .16) for y in (.19, -.19)], (0, 0, 1), .016), 'gilt'), (fix(*tf(lathe([(.0, .03), (.05, .025), (.07, .01), (.075, 0)], 20), rx(90), c + [0, .36, .036])), 'gilt'), (tally(c + [0, -.36, .04], (1, 0, 0), O, .18, 5, .016, .006), 'gilt')]
    slab(U, bn, hi, box(c, (.415, 1.13, .07)), bn, dens=1.3); U.add(bn + 'Ring', [(ring(c + [-s * .13, 0, .06], .055, .011, (0, 0, 1), 20, 8), 'gilt')], '', bn, low=ring(c + [-s * .13, 0, .06], .055, .012, (0, 0, 1), 8, 4), g2=('drop',), g3=('drop',))
props.padlock(U, A3(.02, 1.50, 1.375), np.eye(3), 'DoorL', 2.6)
# the ram: lashed thigh bones behind a horned bronze skull
for i, a in enumerate((0, 120, 240)): d = .055 * A3(np.sin(np.radians(a)), np.cos(np.radians(a)), 0); femur(U, f'RamBone{i}', A3(0, 1.38, .98) + d, A3(0, 1.38, .40) + d, .042, 'Ram', tri=120, far=False)
for z in (.52, .82): lash(U, f'RamLash{z}', (0, 1.38, z), (0, 0, 1), .11, .09, 'Ram', 'iron')
skull(U, 'RamHead', (0, 1.40, 1.05), ry(0), 1.30, 'Ram', tri=1300, mat='verdigris', far=False)
for s in (1, -1): t = np.linspace(0, 1, 26); a = t * 6.0; r = .15 * (1 - .62 * t); hp = np.stack([s * (.10 + .17 * t ** .8), 1.47 + r * np.sin(a) + .02, 1.02 - r * np.cos(a) * 1.0 + .06], 1); rr = np.interp(t, [0, .3, 1], [.045, .042, .006]) * (1 + .10 * np.sin(np.arange(26) * 2.6)); U.add(f'Horn{s}', [(tube(hp, rr, 14), 'gilt')], '', 'Ram', low=tube(hp[::3], rr[::3], 6), g1=(f'Horn{s}', 'mesh', tube(hp[::5], rr[::5], 4)), g2=(f'Horn{s}', 'mesh', tube(hp[::8], rr[::8], 3)), g3=('drop',))
for n, s, z in (('FL', 1, .95), ('FR', -1, .95), ('BL', 1, -1.0), ('BR', -1, -1.0)): wheel(U, f'W{n}', (s * 1.12, .60, z), .60, f'Wheel.{n}', s, spokes=12, w=.11, hub=.13, seg=24)
U.build('/tmp/cc/out/mausoleum-engine')
