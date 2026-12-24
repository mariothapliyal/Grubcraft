"""Hatchery Pit, 3 x 3. A crater of living armour, open to the sky: a pool of Grub at the bottom with larvae and
eggs in it, a low lit ramp at the front where the hatchlings crawl out, four horns curving over the rim, and a
breathing stack at the back."""
import sys
from brood_parts import *

def wall_h(a):                                    # the rim drops to a ramp at the front
    return .40 + .60 * smooth(.38, .72, adiff(a, -90))
PR = [(1.40, -.02), (1.41, .35), (1.36, .8), (1.24, 1.2), (1.08, 1.5), (.96, 1.66)]
_p = np.array(PR); _k = np.linspace(0, 1, len(PR)); _r = PchipInterpolator(_k, _p[:, 0], extrapolate=True); _z = PchipInterpolator(_k, _p[:, 1], extrapolate=True)
OUT = body(lambda p, q: np.moveaxis(np.array(np.broadcast_arrays(_r(p) * squircle(q, 4) * np.cos(q), _r(p) * squircle(q, 4) * np.sin(q), _z(p))), 0, -1), (0, 0, .7))

def build():
    s = S.Structure('hatchery-pit'); D = np.radians
    pad(s, 1.40, .22, seed=2)
    # ---- the pit's own flesh: inner wall, lip and outer flank in one skin
    f = lathe([(0, .30), (.42, .30), (.58, .36), (.70, .62), (.80, 1.0), (.90, 1.28), (.99, 1.36), (1.08, 1.32), (1.18, 1.05), (1.27, .6), (1.32, .1), (1.25, -.2), (0, -.22)], n=3.6, rm=lobes(4, .02), hm=wall_h)
    s.add('bowl', lumpy(f, .03, 3, 4, 3), S.meat(k=3.2, tone=('#4a1f2c', '#b06a68'), fold=26, amp=.004), '34D', dens=.8, split=1, imp=.4)
    # ---- armour: seven tall plates round it, each lapping the next, and a skirt of smaller ones
    shield = SHIELD
    TM = S.shell(team=S.band(.60, .80)); PL = S.shell(k=2.4)
    ang = [-38, 5, 48, 90, 132, 175, 218]; F = [plate(OUT, .02, [.86, 1.0, 1.06, 1.12, 1.05, .98, .87][i], D(a - 31), D(a + 31), thick=.075, lift=.05, side=.03, wide=shield, wave=.012, seed=i, curl=.06, keel=.05) for i, a in enumerate(ang)]
    lk = ['34', '34D', '4', '4', '4D', '34', '34D']
    for n, ids, m in (('plateA', (0, 4), TM), ('plateB', (1, 5), TM), ('plateC', (2, 6), TM), ('plateD', (3,), TM)):
        s.add(n, F[ids[0]], m, lk[ids[0]], insts=[(F[i], lk[i]) for i in ids[1:]], split=2)
    s.add('plate_hurt', F[2], S.crack(TM, 3), 'D', insts=[(F[5], 'D', (None, jag(4, .55, .12))), (F[0], 'D', (None, jag(11, .60, .15))), (F[3], 'D', (None, jag(7, .74, .1)))], dens=.7, cut=(None, jag(2, .62, .13)))
    SK = body(lambda p, q: OUT(p, q) * np.array([1.045, 1.045, 1]), (0, 0, .5)); g = np.random.default_rng(6); sk = []
    for i, a in enumerate(np.linspace(-52, 232, 10)): sk.append(plate(SK, 0, .30 + g.uniform(-.03, .05), D(a - 19), D(a + 19), thick=.06, lift=.06, side=-.025, wide=shield, wave=.02, seed=20 + i, curl=.05))
    s.add('skirtA', sk[0], PL, '234D', insts=[(x, '234D') for x in sk[2::2]], dens=.9); s.add('skirtB', sk[1], S.shell(k=2.4, tone=('#2a1210', '#5e2c1a')), '234D', insts=[(x, '234D') for x in sk[3::2]], dens=.9)
    # ---- the front lip: a ridged tongue between two tusks, a lit groove down it
    B = body(lambda p, q: np.stack(np.broadcast_arrays(q * (1 + .12 * p), -.62 - .92 * p, .52 - .06 * p - .42 * np.asarray(p) ** 3 + .10 * (np.asarray(q) / .38) ** 2), -1), (0, -1, -.5))
    def tongue(c):
        r = S.meat(k=2.4, tone=('#5a2030', '#c47c74'), fold=44, amp=.006)(c); g = np.exp(-((c.get('across') - .5) / .07) ** 2) * (1 - c.get('inside')); r['col'] = mix(r['col'], S.srgb(S.LIME) * .6, g); r['h'] = r['h'] - g * .03; r['emis'] = r['emis'] + g[..., None] * .5 * S.srgb(S.LIME); r['rough'] = mix(r['rough'], .1, g); return r
    s.add('tongue', plate(B, 0, 1, -.36, .36, thick=.12, lift=.0, wave=.015, seed=3, edge=.12), tongue, '34D')
    horns(s, [(V(x * .50, -1.18, .22), V(x * .30, -1.52, .78), .115, (x * .35, -.25, 0)) for x in (-1, 1)], '34D', 'tusk', split=1)
    # ---- ribs down the inside, a pool, larvae and eggs
    ri = [tube([polar(.60, a, .30, 3.6), polar(.76, a + 3, .78, 3.6), polar(.88, a + 5, 1.18, 3.6), polar(1.02, a + 6, 1.42, 3.6)], .05, taper=.6) for a in np.linspace(-40, 220, 10)]
    s.add('rib', ri[0], S.horn(k=1.8, tip_at=2), '34D', insts=[(x, '34D') for x in ri[1:]], dens=.8, split=0)
    s.add('pool', lathe([(0, .385), (.35, .385), (.62, .38), (.70, .36), (.5, .25), (0, .25)], n=3.0, rm=lobes(8, .03)), S.goo_mat(), '234D', dens=1.3, split=0)
    larvae(s, [((.27, .05, .47), .17, .085, 20, ('x', 14)), ((-.26, .22, .46), .16, .08, 200, ('y', 12)), ((-.10, -.28, .45), .15, .075, 100, ('x', -10))], '4D')
    eggs(s, clutch((.05, .42, .40), .085, 9, 3) + clutch((-.45, -.12, .44), .07, 4, 5) + clutch((.50, -.22, .44), .07, 4, 6), '34D', 'pitegg')
    eggs(s, clutch(polar(1.02, 28, 1.44, 4), .085, 4, 1) + clutch(polar(1.0, 152, 1.44, 4), .085, 5, 2), '4', 'rimegg')
    # ---- horns over the rim, the stack behind
    H = lambda a, h, r: (polar(1.12, a, 1.05, 4), polar(.52, a + 4, h, 4), r, tuple(np.r_[polar(.30, a)[:2], .05]))
    horns(s, [H(24, 2.55, .15) + ('4',), H(156, 2.6, .155) + ('4D',), H(-36, 2.1, .13) + ('34',), H(-144, 2.15, .13) + ('34',), H(24, 2.55, .15) + ('D', (None, jag(5, .45, .05))), H(-144, 2.15, .13) + ('D', (None, jag(8, .3, .05)))], split=2)
    ring_stack(s, [(0, 1.12, .35), (0, 1.26, 1.2), (0, 1.22, 2.1), (.02, 1.02, 2.92)], .33, .21, 6, '4D', team=None, cutlook='4')
    s.add('drip', lathe([(0, 2.0), (.1, 1.98), (.17, 1.9), (.12, 1.7), (0, 1.66)], c=(0, 1.22), n=2), S.goo_mat(.4), 'D', split=0)
    spiracles(s, [(polar(1.42, a, .72, 4) + 0, (np.cos(rad(a)), np.sin(rad(a)), .35), l) for a, l in ((5, '34D'), (48, '4'), (132, '4D'), (175, '34'), (-38, '34D'), (218, '34D'))])
    # ---- feet and roots
    leg(s, [(*polar(1.72, a, 0, 3.4)[:2], a) for a in (-48, 12, 52, 128, 172, 228)])
    roots(s, [(*polar(1.52, a, 0, 3.4)[:2], a + d) for a, d in ((-70, 12), (-20, -14), (30, 10), (72, 16), (108, -12), (152, 8), (198, 14), (-112, -8))])
    # ---- stage 1: a resin heap full of eggs; stage 2: ribs in a cocoon; stage 3 keeps the cocoon at the back
    resin_heap(s, (0, .05), .95, .75, '1'); g = np.random.default_rng(9)
    eggs(s, [(polar(q, a, .72 * (1 - (q / 1.0) ** 2) + .1, 2.2), .115, (np.cos(rad(a)) * q, np.sin(rad(a)) * q, .8)) for q, a in zip(np.sqrt(np.linspace(.0, .7, 16)), np.arange(16) * 137.5)], '1', 'seedegg', dens=.8)
    peg = [(polar(1.22, a, .1, 3.4), polar(1.30, a + 4, .1 + g.uniform(.35, .6), 3.4), .05, (0, 0, 0)) for a in np.linspace(-80, 250, 11)]
    horns(s, peg, '1', 'peg', split=0)
    IN = body(lambda p, q: OUT(p, q) * np.array([.96, .96, .95]) + V(0, 0, .02), (0, 0, .7))
    Rb = lambda a, l: (tube([polar(1.40, a, -.05, 4), polar(1.43, a, .5, 4), polar(1.28, a, 1.15, 4), polar(1.0, a, 1.6, 4), polar(.80, a, 1.72, 4)], .075, taper=.45), l)
    rb = [Rb(a, l) for a, l in ((-62, '2'), (-16, '2'), (27, '23'), (69, '23'), (111, '23'), (153, '23'), (196, '2'), (242, '2'))]
    s.add('cage', rb[0][0], S.horn(k=2, tip_at=2), '2', insts=rb[1:], dens=.7, keep=True, split=0)
    co = [membrane(IN, .0, .97, D(a - 24), D(a + 24), thick=.035, seed=i, wave=.008) for i, a in enumerate((-39, 5, 48, 90, 132, 175, 218))]
    s.add('cocoonA', co[2], S.film_mat(), '23', insts=[(co[i], l) for i, l in ((4, '23'), (0, '2'), (6, '2'))], dens=.7); s.add('cocoonB', co[3], S.film_mat(), '23', insts=[(co[1], '2'), (co[5], '2')], dens=.7)
    # ---- rubble: the pit sunk in on itself, plates and horns lying about, Grub leaking away
    s.add('sunk', lumpy(lathe([(0, .16), (.45, .14), (.8, .42), (1.0, .5), (1.2, .3), (1.42, .03), (1.35, -.2), (0, -.25)], n=3.2, rm=lobes(14, .09), hm=lambda a: .75 + .35 * np.sin(2 * a + 1) * np.sin(3 * a)), .09, 2.2, 7, 3), S.crack(S.meat(k=3, tone=('#2c141a', '#6e3b3e'), wet=.4), 9, seep=.3), 'R', dens=.45)
    s.add('spill', lathe([(0, .20), (.4, .20), (.62, .17), (.5, .05), (0, .05)], c=(.05, -.1), n=2, rm=lobes(3, .16)), S.goo_mat(.35), 'R', dens=.6)
    lay = lambda i, ax, dg, t, c: (move(F[i], (ax, dg), t, F[i](np.array(.3), np.array(.5))), 'R', c)
    s.parts[[p.name for p in s.parts].index('plate_hurt')].insts += [S.Inst(*lay(0, (0.5, .7, 0), 62, (-.15, -.1, -.22), (None, jag(2, .62, .13)))), S.Inst(*lay(2, (.8, -.5, 0), -58, (0, .1, -.3), (jag(3, .3, .1), None))), S.Inst(*lay(4, (.7, .7, 0), -50, (-.2, 0, -.25), None)), S.Inst(*lay(6, (.7, -.6, .3), 65, (.2, 0, -.25), (None, jag(5, .5, .13))))]
    h0 = s.parts[[p.name for p in s.parts].index('horn')]; q = h0.insts[0].fn
    h0.insts += [S.Inst(move(q, ('y', 78), (.1, -.5, -.85), (.9, .45, 1.2)), 'R', (jag(1, .2, .04), None)), S.Inst(move(q, ('x', -84), (-1.7, -.4, -.85), (.9, .45, 1.2)), 'R', (None, jag(1, .6, .04)))]
    return s

if __name__ == '__main__': build().build(sys.argv[1], size=int(sys.argv[2]) if len(sys.argv) > 2 else 4096)
