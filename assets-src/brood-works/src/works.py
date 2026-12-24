"""Spine Stakes, Husk Barricade and Burrow Nest: one tile each, the line along y (z in the game), the outside +x.   works.py OUT [size] [name ...]"""
from works_parts import *
from walls_bits import husk
RUN = {'4': '', 'B': '_run_b', 'C': '_run_c', 'H': '_half_run', 'D': '_damaged', '1': '_stage1', '2': '_stage2', '3': '_stage3', 'R': '_rubble'}

def stakes():
    s = S.Structure('spine-stakes', 'wall', far=.6, budget=(4200, 1300, 360, 90)); s.names = RUN; s.pieces = 5; g = np.random.default_rng(3)
    # one long root lies under the line and every spine grows out of it
    rt = lambda k, y0=-.5, y1=.5: beam(-.10, .10, -.10, .095, y0, y1, sq=2.4, amp=.03, seed=k, freq=6); s.add('root', rt(1), FLESH, '4', insts=[(rt(1), 'D3'), (rt(2), 'B'), (rt(3), 'C'), (rt(4, -.25, .25), 'H'), (rt(5), '2'), (rt(6), '1'), (rt(7), 'R')], dens=.9, keep=True, umin=5, imp=.9)
    # spines: (y, lean out +1 / in -1, length); long ones look outwards
    V_ = {'4D3': [(-.42, 1, .82), (-.26, -1, .56), (-.10, 1, .90), (.08, -1, .60), (.23, 1, .78), (.41, 1, .66)], 'B': [(-.40, -1, .58), (-.27, 1, .86), (-.05, 1, .74), (.12, -1, .62), (.27, 1, .92), (.44, -1, .5)], 'C': [(-.44, 1, .7), (-.30, 1, .88), (-.12, -1, .60), (.05, 1, .80), (.24, -1, .56), (.38, 1, .84)], 'H': [(-.17, 1, .82), (.0, -1, .58), (.16, 1, .76)]}
    big, col, sml = [], [], []
    for l, L in V_.items():
        for i, (y, d, h) in enumerate(L):
            b = V(-.04 * d, y, .02); t = V(d * (.18 + .20 * h), y + g.uniform(-.05, .05), h * .80); r = .040 + .016 * h; cut = None; lk = l
            if l == '4D3':
                big.append((spine(b, t, r, bend=(-.05 * d, 0, .05)), '4')); lk = '43'
                if i in (1, 4): big.append((spine(b, t, r, bend=(-.05 * d, 0, .05)), 'D3' if i == 1 else 'D', (None, jag(i, .42, .07))))
                elif i in (0, 3): big.append((spine(b, t, r, bend=(-.05 * d, 0, .05)), 'D3'))
                elif i == 2: big.append((lay(spine(b, t, r), 7, to=(.22, .02), tilt=80, sink=.03), 'DR'))
                else: big.append((spine(b, t, r, bend=(-.05 * d, 0, .05)), '3', (None, jag(i, .55, .05))))
            else: big.append((spine(b, t, r, bend=(-.05 * d, 0, .05)), l))
            c = V(*b) + (V(*t) - V(*b)) * .03; e = V(*b) + (V(*t) - V(*b)) * .26; col.append((sleeve(Path([c, e], (0, 1, 0), straight=True), [(0, r * 1.45), (.4, r * 1.62), (1, r * 1.30)], 0, 1, lip=.012, depth=.03), l if l != '4D3' else ('4D3' if i != 2 else '4D')))
    s.add('spine', big[0][0], S.horn(k=1.4), big[0][1], insts=big[1:], dens=1.0, split=1, keep=True, imp=1.6); s.add('collar', col[0][0], S.shell(k=1.1), col[0][1], insts=col[1:], dens=1.0, split=0, imp=.9)
    F = body(lambda p, q: np.stack(np.broadcast_arrays(.02 + .15 * np.asarray(p, float), np.asarray(q, float), .15 - .16 * np.asarray(p, float) ** 1.5), -1), (0, 0, -1)); M = body(lambda p, q: F(p, q) * np.array([-1, 1, 1]), (0, 0, -1)); pl = lambda B, a, b, k: plate(B, 0, 1, a, b, thick=.035, lift=.005, curl=.02, keel=.015, wide=SHIELD, wave=.012, seed=k)
    s.add('scuteT', pl(F, -.30, .02, 1), TEAM(.30, .62, .9), '4D', insts=[(pl(F, .02, .34, 2), 'B'), (pl(F, -.24, .10, 3), 'C'), (pl(F, -.20, .12, 4), 'H')], dens=1.2); s.add('scuteP', pl(M, -.1, .24, 5), PLAIN, '43D', insts=[(pl(M, -.36, -.02, 6), 'BR'), (pl(M, .10, .42, 7), 'C'), (pl(F, .10, .42, 8), '43')], dens=1.1)
    tendril(s, [(.09, -.38, -20), (-.09, -.18, 200), (.09, .05, 25), (.09, .33, -15), (-.09, .36, 165)], '1234BCDR')
    sb = lambda y, d, h: spine((-.02 * d, y, .02), (d * .12, y, h), .040, bend=(-.02 * d, 0, .02)); s.add('bud', sb(-.38, 1, .22), S.horn(k=1.1), '1', insts=[(sb(y, d, h), '1') for y, d, h in ((-.12, -1, .18), (.15, 1, .24), (.39, -1, .16))] + [(sb(y, d, h * 1.9), '2') for y, d, h in ((-.42, 1, .24), (-.26, -1, .18), (-.10, 1, .26), (.08, -1, .20), (.23, 1, .22), (.41, 1, .2))], dens=1.0, split=0, keep=True, imp=1.4)
    fm = lambda y, k: lumpy(ovoid((0, y, .13), .095, .32, (0, .1, 1), .4), .010, 9, k, 2); s.add('sac', fm(-.22, 1), S.film_mat(cell=.12, light=.3), '1', insts=[(fm(.28, 2), '1'), (fm(.02, 3), '2')], dens=.9, split=0)
    bs = [lay(spine((0, 0, 0), (0, 0, .5), .045), 20 + i, to=t, tilt=82, sink=.02) for i, t in enumerate(((-.2, -.25), (.12, .30), (-.12, .10)))]; s.add('shards', bs[0], S.crack(S.horn(k=1.4), 3, size=.14, wide=.006, seep=.1), 'R', cut=(jag(1, .2, .06), None), insts=[(bs[1], 'R', (None, jag(2, .6, .06))), (bs[2], 'R', (jag(5, .3, .06), None))], dens=.9); return s

def barricade():
    s = S.Structure('husk-barricade', 'wall', far=.6, budget=(5500, 1800, 480, 120)); s.names = RUN; s.pieces = 7; H, T = .68, .55
    # spat resin holds the heap together; every run ends in the same section
    rs = lambda k, h=.42, y0=-.5, y1=.5, top=None: beam(-.20, .20, -.16, h, y0, y1, sq=2.5, amp=.03, seed=k, freq=4.5, top=top); dp = lambda x, y: .20 * smooth(.34, .10, np.abs(y - .04))
    s.add('resin', rs(1), RESIN, '4', insts=[(rs(2), 'B'), (rs(3), 'C'), (rs(4, y0=-.25, y1=.25), 'H'), (rs(5, .30), '3'), (rs(6, .16), '2'), (rs(7, .08), '1')], dens=.7, keep=True, umin=5, imp=.7); s.add('resinx', rs(8, top=dp), S.crack(RESIN, 4, size=.3, wide=.010, seep=.2), 'D', insts=[(rs(9, .15), 'R')], dens=.7, keep=True, umin=5, imp=.8)
    # shed husks: empty curled carapaces heaved up against each other, back outwards. (x, y, z, length, width, roll, yaw)
    Q = {'4': [(.13, -.33, .28, .52, .36, 8, 6), (.15, .02, .30, .56, .38, -6, -8), (.13, .35, .27, .50, .34, 4, 10), (-.13, -.18, .28, .50, .36, -5, 186), (-.14, .20, .29, .54, .38, 7, 172)], 'B': [(.14, -.30, .30, .58, .42, -10, -6), (.13, .10, .27, .50, .36, 9, 8), (.14, .38, .30, .52, .28, -4, -4), (-.13, -.30, .27, .50, .34, 6, 176), (-.14, .08, .30, .56, .38, -8, 188), (-.12, .38, .26, .46, .28, 3, 180)], 'C': [(.14, -.38, .27, .50, .30, 6, 4), (.15, -.05, .31, .58, .44, 5, -5), (.13, .33, .28, .52, .36, -8, 9), (-.13, -.10, .29, .54, .42, 8, 178), (-.13, .30, .27, .48, .36, -6, 184)], 'H': [(.14, -.08, .30, .56, .36, 6, 5), (-.13, .06, .28, .52, .38, -5, 182)]}
    A, B_ = [], []
    for l, L in Q.items():
        for i, (x, y, z, ln, w, r, yw) in enumerate(L):
            f = husk((x, y, z), ln, w, r, yw, 17 * i + ord(l)); k = l
            if l == '4':
                k = '4D3' if i in (0, 3) else '4' + ('D' if i in (2, 4) else ''); (A if i % 2 == 0 else B_).append((f, k))
                if i == 1: A.append((lay(husk((0, 0, 0), ln, w, 0, 0, 5), 4, to=(.22, .05), tilt=70, sink=.05), 'D', (None, jag(3, .7, .12))))
            else: (A if (i + ord(l)) % 2 == 0 else B_).append((f, k))
    A += [(lay(husk((0, 0, 0), .5, .36, 0, 0, 6), 9, to=(.10, -.22), tilt=75, sink=.06), 'R', (None, jag(5, .6, .12))), (lay(husk((0, 0, 0), .5, .36, 0, 0, 7), 11, to=(-.08, .22), tilt=70, sink=.06), 'R', (jag(6, .3, .12), None)), (lay(husk((0, 0, 0), .5, .38, 0, 0, 8), 13, to=(.0, -.05), tilt=80, sink=.04), '1')]; B_ += [(lay(husk((0, 0, 0), .5, .38, 0, 0, 9), 14, to=(.08, -.25), tilt=60, sink=.05), '2'), (lay(husk((0, 0, 0), .5, .38, 0, 0, 10), 15, to=(-.05, .2), tilt=60, sink=.05), '2')]
    def hm(tone, team=None):
        m = S.shell(k=1.2, tone=tone, team=team)
        def f(c): r = m(c); i = c.get('inside'); r['col'] = mix(r['col'], S.srgb('#c79a62') * .55, i * .8); r['rough'] = clamp(r['rough'] + .12); return r
        return f
    s.add('huskA', A[0][0], hm(S.K.MAHOGANY, lambda c: smooth(.40, .43, c.v + .015 * noise(c.P, 5, 1, 3)) * (1 - smooth(.60, .63, c.v + .015 * noise(c.P, 5, 1, 3))) * (1 - c.get('inside'))), A[0][1], insts=A[1:], dens=1.0, keep=True, imp=1.4); s.add('huskB', B_[0][0], hm(('#3a2416', '#8a6238')), B_[0][1], insts=B_[1:], dens=1.0, keep=True, imp=1.4)
    # the beam on top: a rib as long as a man, lashed down with sinew; and dead legs clawing out of the heap
    bm = lambda k, z=.60, y0=-.5, y1=.5: beam(-.055, .055, z - .06, z + .055, y0, y1, sq=2.4, amp=.010, seed=k, freq=7); s.add('ribbeam', bm(1), BONE, '4', insts=[(bm(2), 'B'), (bm(3), 'C'), (bm(4, y0=-.25, y1=.25), 'H'), (bm(1), 'D', (None, jag(2, .42, .05))), (bm(1, .10), 'R', (jag(3, .3, .06), jag(4, .8, .05)))], dens=.9, keep=True, umin=5, imp=.9)
    ls = lambda y: sweep(Path([(.17, y, .34), (.10, y + .01, .62), (0, y + .02, .685), (-.10, y + .03, .62), (-.17, y + .03, .34)], (0, 1, 0)), [(0, 0), (.01, .020), (.5, .024), (.99, .020), (1, 0)], xs=lambda a, t: 1 + .14 * np.sin(3 * a + 30 * t)); s.add('lash', ls(-.36), S.root_mat(.12), '4D', insts=[(ls(.30), '4'), (ls(-.1), 'BH'), (ls(.40), 'B'), (ls(-.40), 'C'), (ls(.14), 'C')], dens=1.0, split=0)
    lg = lambda x, y, k: limb([V(x * .16, y, .36), V(x * .27, y + .03 * k, .60), V(x * .30, y + .06 * k, .70)], .034, .022); cl = lambda x, y, k: spike(None, None, .024, pts=[V(x * .295, y + .055 * k, .67), V(x * .32, y + .09 * k, .78), V(x * .40, y + .12 * k, .80)]); lk = [(1, -.18, 1, '4B'), (-1, -.40, 1, '4C'), (1, .22, -1, '4C'), (-1, .36, -1, 'B'), (1, -.42, 1, 'BD'), (1, .12, 1, 'H'), (-1, .05, 1, 'D')]
    s.add('leg', lg(*lk[0][:3]), S.shell(k=1.0, tone=S.K.BLACKENED), lk[0][3], insts=[(lg(*q[:3]), q[3]) for q in lk[1:]], dens=1.0, split=0, imp=1.2); s.add('claw', cl(*lk[0][:3]), HORN, lk[0][3], insts=[(cl(*q[:3]), q[3]) for q in lk[1:]], dens=1.1, split=0)
    sp = lambda y, z, L: spine((.16, y, z), (.16 + L, y + .03, z + .12), .034, (0, 0, -.03)); s.add('spike', sp(-.12, .22, .26), HORN, '4', insts=[(sp(.20, .26, .24), '43'), (sp(-.44, .24, .22), '4D'), (sp(-.05, .24, .26), 'B'), (sp(.27, .22, .24), 'B'), (sp(-.25, .24, .25), 'C'), (sp(.13, .22, .24), 'C'), (sp(.12, .24, .25), 'H')], dens=1.0, split=0)
    horns(s, [((x, y, .0), (x * 1.05, y, h), .026, (0, 0, 0)) for x, y, h in ((.2, -.4, .5), (-.2, -.1, .44), (.2, .15, .52), (-.2, .4, .46))], '12', 'peg', split=0); s.add('skin', beam(-.19, .19, .26, .60, -.1, .49, sq=2.6, amp=.02, seed=8, freq=6), S.film_mat(cell=.2), '3', dens=.7, imp=.8); return s

def nest():
    s = S.Structure('burrow-nest', 'wall', far=.5, budget=(3000, 1000, 300, 80)); s.names = {'4': '', '1': '_stage1', 'O': '_burst'}; s.pieces = 0; SOIL = S.hue(S.resin_mat(.0), (.27, .24, .27), .45)
    md = lambda h, k, rim=0: lumpy(lathe([(0, h), (.14, h), (.26, h * .93), (.36, h * .5), (.44, .012), (.455, -.07), (.36, -.16), (0, -.17)], (0, 0), 2.4, lobes(k, .05)), .016, 8, k, 3); op = lumpy(lathe([(0, -.05), (.07, -.05), (.12, .0), (.155, .10), (.20, .165), (.27, .14), (.37, .07), (.45, .010), (.462, -.08), (.36, -.17), (0, -.18)], (0, 0), 2.3, lobes(4, .08)), .018, 8, 4, 3)
    s.add('mound', md(.10, 3), SOIL, '4', insts=[(md(.075, 5), '1')], dens=1.0, keep=True, umin=6, imp=1.0)
    M = S.resin_mat(.0)
    def om(c): r = SOIL(c); q = np.linalg.norm(c.P[..., :2], axis=-1); k = smooth(.19, .12, q) * (1 - (c.N[..., 2] < -.5)); r['col'] = mix(r['col'], S.srgb('#1a0a10'), k); g = smooth(.09, .03, q) * k; r['emis'] = r['emis'] + (g * .5)[..., None] * S.srgb(S.LIME); return r
    s.add('crater', op, om, 'O', dens=1.0, keep=True, umin=6, imp=1.2)
    # the lid: four leaves of hardened skin closed over the mouth, dirt-coloured; burst, they are thrown back
    def leaf_(a, up): 
        d = V(np.cos(D(a)), np.sin(D(a)), 0); q = V(-d[1], d[0], 0)
        if up: B = body(lambda p, t: d * (.17 + .13 * np.asarray(p, float) ** 1.0)[..., None] + q * np.asarray(t, float)[..., None] * 1.0 + V(0, 0, 1) * (.12 + .13 * np.sin(np.asarray(p, float) * 1.7))[..., None], (0, 0, -.5))
        else: B = body(lambda p, t: d * (.20 - .19 * np.asarray(p, float))[..., None] + q * (np.asarray(t, float))[..., None] + V(0, 0, 1) * (.095 + .030 * np.sin(np.pi / 2 * np.asarray(p, float)))[..., None], (0, 0, -1))
        return plate(B, 0, 1, -.135, .135, thick=.022, lift=.0, side=.006, keel=.006, wave=.02, wide=lambda t: 1.0 - .82 * t ** 1.4, seed=int(a), edge=.06)
    s.add('leaf', leaf_(20, 0), S.hue(S.film_mat(cell=.09, light=.10), (.62, .56, .50), .2), '4', insts=[(leaf_(a, 0), '4') for a in (92, 164, 236, 308)] + [(leaf_(a, 1), 'O') for a in (20, 92, 164, 236, 308)], dens=1.2, keep=True)
    ps = [(.27, 40), (.31, 110), (.26, 190), (.33, 255), (.29, 330)]; pl = lambda r, a, k: lay(ovoid((0, 0, 0), .040, .10, (1, .3, .4)), k, to=(r * np.cos(D(a)), r * np.sin(D(a))), tilt=20, sink=-.045); s.add('grit', pl(*ps[0], 1), S.hue(RESIN, (.75, .68, .62), .1), '4O1', insts=[(pl(r, a, i + 2), '4O1') for i, (r, a) in enumerate(ps[1:])], dens=1.0, split=0)
    tendril(s, [(*polar(.35, a, 0, 2)[:2], a + d) for a, d in ((15, 40), (75, -44), (140, 42), (205, -38), (290, 44))], '4O', r=.015, L=.12)
    fg = lambda a, r=.165, h=.17: spike(V(*polar(r, a, .09, 2)), V(*polar(r * .80, a, h, 2)), .014, bend=tuple(polar(.015, a, 0, 2))); s.add('fang', fg(0, .185, .25), HORN, 'O', insts=[(fg(a, .185, .25), 'O') for a in (60, 120, 180, 240, 300)] + [(fg(a, .215, .135), '4') for a in (56, 128, 200, 272, 344)], dens=1.2, split=0)
    eggs(s, [((.23, -.19, .13), .048, (.4, -.3, 1)), ((.30, -.13, .10), .038, (.6, -.2, 1)), ((-.26, .20, .11), .042, (-.4, .3, 1))], '4O', 'egg', glow=.3); eggs(s, [((.05, .03, .10), .055, (.1, 0, 1)), ((-.08, -.05, .10), .05, (-.2, 0, 1)), ((.03, -.13, .09), .045, (0, -.3, 1)), ((-.05, .12, .09), .04, (0, .3, 1))], '1', 'seed')
    s.add('spill', lathe([(0, .012), (.10, .012), (.155, .006), (.165, -.02), (0, -.02)], (.29, -.29), 2, lobes(3, .10)), S.goo_mat(.35), 'O', dens=.9, split=0); return s

ALL = {'spine-stakes': stakes, 'husk-barricade': barricade, 'burrow-nest': nest}
if __name__ == '__main__': go(ALL)
