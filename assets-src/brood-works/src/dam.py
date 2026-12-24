"""The Chitin Dam kit: one lane tile each, 1 x 1, walkway at 1.00, body down to -1.5, parapets from x 0.52 out.
+x is the outer side: the reservoir for `upstream`, the spillway for `downstream` and `sluice`.   dam.py OUT [size]"""
from works_parts import *
TOP = 1.0; NAMES = {'4': '', '1': '_stage1', '2': '_stage2', '3': '_stage3', 'D': '_damaged', 'k': '_deck', 'p': '_parapet', 'u': '_upstream', 'd': '_downstream', 'g': '_sluice'}
ALLK = '4Dkpudg'

def dam():
    s = S.Structure('chitin-dam', 'wall', far=.8, budget=(5000, 1700, 480, 130)); s.names = NAMES; s.pieces = 8; s.budgets['g'] = (7000, 2400, 650, 180); s.budgets['k'] = (3000, 1000, 300, 80)
    # packed resin in poured courses; the courses run through from tile to tile
    crs = lambda z0, z1, w, k: beam(-w, w, z0, z1, -.5 + .003 * (k % 2), .5 - .003 * (k % 2), sq=3.4, amp=.018, seed=k, freq=5); Z = [(-1.5, -.98, .485), (-1.05, -.55, .50), (-.62, -.12, .49), (-.19, .27, .50), (.20, .62, .487), (.55, .955, .50)]
    C = [crs(*z, i) for i, z in enumerate(Z)]; s.add('courseA', C[0], S.hue(RESIN, (.80, .72, .70)), ALLK + '123', insts=[(C[2], ALLK + '123'), (C[4], ALLK + '23')], dens=.55, umin=5, imp=.6); s.add('courseB', C[1], RESIN, ALLK + '123', insts=[(C[3], ALLK + '123'), (C[5], ALLK + '3')], dens=.55, umin=5, imp=.6)
    s.add('gut', beam(-.47, .47, -1.5, .93, -.485, .485, sq=8), FLESH, ALLK, dens=.25, keep=True, umin=4, imp=.3)
    # shells of dead beetles pressed into the faces like roof tiles
    def wall(sx, x0, x1, z0, z1): return body(lambda p, q: np.stack(np.broadcast_arrays(sx * (x0 + (x1 - x0) * np.asarray(p, float)), np.asarray(q, float), z0 + (z1 - z0) * np.asarray(p, float)), -1), (0, 0, (z0 + z1) / 2))
    E = [(-.505, -.16), (-.18, .19), (.17, .505)]; O = [(-.505, -.33), (-.35, .01), (-.01, .35), (.33, .505)]; TI, PI, DI = [], [], []
    for sx in (-1, 1):
        for r, (z0, z1) in enumerate(((.93, .30), (.40, -.20), (-.10, -.75), (-.62, -1.45))):
            F = wall(sx, .490, .515, z0, z1)
            for i, (a, b) in enumerate(E if r % 2 == 0 else O):
                f = plate(F, 0, 1, a, b, thick=.045, lift=.005, side=.010, curl=.018, keel=.012 if b - a > .25 else 0, wave=.010, wide=(lambda t: 1.04 - .10 * t - .34 * smooth(.62, 1, t) ** 2) if b - a > .25 else None, seed=r * 7 + i + 20 * (sx > 0)); l = 'k4Dpudg' if sx < 0 else ('k4Dp' if r else 'k4Dpudg'); l = l if r or sx > 0 or True else l
                if sx > 0 and r: l = 'k4Dp'
                (TI if (r == 0 and i == 1) else DI if r % 2 else PI).append((f, l + ('3' if r > 1 else '')))
    for n, I, m in (('shellT', TI, TEAM(.42, .64, 1.5)), ('shellP', PI, PLAIN), ('shellD', DI, DARK)): s.add(n, I[0][0], m, I[0][1], insts=I[1:], dens=.8, imp=1.3)
    # the walkway
    W = scallop(.07, 1); W2 = scallop(.05, 2); s.add('bed', beam(-.5, .5, .90, .984, -.498, .498, sq=9), FLESH, ALLK + '3', dens=.5, keep=True, imp=.4)
    fp = lambda x0, x1, y0, y1, k, w=W: floor_plate(x0, x1, y0, y1, TOP, th=.050, seed=k, side=-.011, warp=w); P = [fp(-.507, .507, -.5, -.165, 1), fp(-.507, .06, -.17, .175, 2), fp(.03, .507, -.17, .175, 3), fp(-.507, .507, .17, .5, 4)]
    s.add('floorA', P[0], FLOOR, 'kpudg4', insts=[(P[3], 'kpudg4D')], dens=.9, keep=True); s.add('floorB', P[1], S.hue(FLOOR, (1.12, 1.04, .96)), 'kpudg4', insts=[(P[2], 'kpudg4')], dens=.9, keep=True); XF = S.crack(FLOOR, 3, size=.22, wide=.008, seep=.2)
    s.add('floorX', P[0], XF, 'D', insts=[(P[1], 'D', (jag(4, .5, .15), None)), (P[2], 'D', (None, jag(5, .6, .12)))], dens=.8, cut=(None, jag(2, .55, .12)), keep=True); s.add('floor3', P[0], FLOOR, '3', insts=[(P[1], '3', (None, jag(7, .7, .1)))], dens=.6, keep=True)
    # parapets: a rail of flesh with overlapping scutes on the outside and spines along the top, all outside the lane
    for g, l, n in ((1, '4Dpudg', 'R'), (-1, '4', 'L')):
        m = (lambda f: f) if g > 0 else (lambda f: move(f, ('z', 180)))
        s.add('coping' + n, m(beam(.525, .665, .86, 1.28, sq=3.2, amp=.010, seed=3, freq=6)), S.meat(k=1.6, tone=('#3f1c26', '#8a4c4a'), fold=30), l, dens=.7, umin=5, imp=.8)
        F = body(lambda p, q: np.stack(np.broadcast_arrays(.655 + .035 * np.asarray(p, float), np.asarray(q, float), 1.36 - .50 * np.asarray(p, float)), -1), (0, 0, 1.1)); q = [m(plate(F, 0, 1, a, b, thick=.045, lift=.005, side=.012, curl=.03, keel=.015, wave=.012, wide=lambda t: 1.05 - .25 * smooth(.55, 1, t), seed=i)) for i, (a, b) in enumerate(((-.51, -.15), (-.18, .18), (.15, .51)))]
        s.add('scute' + n, q[0], TEAM(.36, .62, 1.4), l, insts=[(q[2], l)], dens=1.0, keep=True); s.add('scuteB' + n, q[1], PLAIN, l, dens=1.0, keep=True, cut=None)
        S_ = [m(spine((.60, y, 1.24), (.665, y + .03, 1.24 + h), .036, (-.03, 0, 0))) for y, h in ((-.41, .26), (-.25, .33), (-.08, .28), (.09, .35), (.25, .27), (.41, .32))]; s.add('spike' + n, S_[0], HORN, l, insts=[(f, l) for f in S_[1:4]] + [(f, l.replace('D', '')) for f in S_[4:]], dens=1.0, split=0, imp=1.5)
    # upstream: a battered back of great plates, ribbed, that the reservoir leans on
    def batter(x0, x1, z0, z1): return body(lambda p, q: np.stack(np.broadcast_arrays(x0 + (x1 - x0) * np.asarray(p, float) ** 1.2, np.asarray(q, float), z0 + (z1 - z0) * np.asarray(p, float)), -1), (0, 0, (z0 + z1) / 2))
    s.add('lean', beam(.30, .56, -1.5, .84, -.494, .494, sq=6, amp=.01, seed=4, shape=lambda y, z: .24 * (1 - z) ** 1.0), FLESH, 'u', dens=.5, keep=True, umin=5, imp=.6); BT = batter(.57, .86, .86, -1.48); U = []
    for i, (a, b) in enumerate(((0, .30), (.23, .54), (.47, .78), (.71, 1.0))): U.append(plate(BT, a, b, -.505, .505, thick=.06, lift=.01, curl=.035, keel=0, wave=.010, seed=40 + i, edge=.04))
    s.add('hide', U[0], TEAM(.46, .68, 2.0), 'u', dens=.8, keep=True, insts=[]); s.add('hideP', U[1], PLAIN, 'u', insts=[(U[3], 'u')], dens=.8, keep=True); s.add('hideD', U[2], DARK, 'u', dens=.8)
    rb = lambda y: sweep(Path([(.52, y, .92), (.66, y, .55), (.78, y, -.1), (.90, y, -.8), (.93, y, -1.5)], (0, 1, 0)), [(0, 0), (.01, .045), (.2, .058), (.7, .064), (.995, .055), (1, 0)], xs=lambda a, t: 1 + .06 * np.sin(40 * t)); s.add('rib', rb(-.30), HORN, 'u', insts=[(rb(.28), 'u')], dens=.8, split=0, umin=4)
    # downstream: tongues of shell like shelf fungus, each step lower and further out, for the water to run down
    ST = ((.60, .62, .30), (.80, .16, .40), (.98, -.34, .52)); T1, T2 = [], []
    for i, (x, z, h) in enumerate(ST):
        for j, (a, b) in enumerate((((-.505, .03), (-.01, .505)), ((-.505, -.14), (-.17, .19), (.16, .505)), ((-.505, .06), (.03, .505)))[i]):
            F = body(lambda p, q, x=x, z=z: np.stack(np.broadcast_arrays(x - .26 + .38 * np.sin(np.pi / 2 * np.asarray(p, float)), np.asarray(q, float), z + .02 - .16 * (1 - np.cos(np.pi / 2 * np.asarray(p, float))) - .02 * np.asarray(p, float)), -1), (0, 0, -3)); (T1 if j % 2 == 0 else T2).append((plate(F, 0, 1, a, b, thick=.06, lift=.0, side=.012, keel=-.02, wave=.012, wide=lambda t: 1.0 - .10 * smooth(.7, 1, t), seed=60 + 4 * i + j), 'd'))
    s.add('tongue', T1[0][0], PLAIN, 'd', insts=T1[1:], dens=.9, keep=True); s.add('tongueB', T2[0][0], S.hue(PLAIN, (1.15, 1.02, .9)), 'd', insts=T2[1:], dens=.9)
    st = lambda x, z, k=0: beam(.30, x + .02, -1.5, z - .06, -.497 + .004 * k, .497 - .004 * k, sq=5, amp=.014, seed=k, freq=5); s.add('step', st(.66, .56, k=1), RESIN, 'd', insts=[(st(.86, .06, k=2), 'd'), (st(1.05, -.46, k=3), 'd')], dens=.6, keep=True, umin=5, imp=.6)
    wt = lambda x, z, y, h: spike(V(x, y, z), V(x + .03, y, z - h), .030, bend=(.02, 0, 0), sink=.02); s.add('drip', wt(.70, .50, -.22, .2), S.hue(RESIN, (1.1, 1.1, .9)), 'd', insts=[(wt(.71, .50, .30, .26), 'd'), (wt(.90, .02, .0, .24), 'd'), (wt(.90, .02, -.38, .18), 'd'), (wt(1.08, -.5, .2, .3), 'd'), (wt(1.08, -.5, -.25, .22), 'd')], dens=.8, split=0)
    # the sluice: a gullet in the face, toothed, shut by its own lips; it glows where the Grub runs in it
    B = [beam(.30, .92, -1.5, .62, y0, y1, sq=4, amp=.02, seed=9 + i, freq=4, shape=lambda y, z: .16 * (1 - z)) for i, (y0, y1) in enumerate(((-.488, -.27), (.27, .488)))]; s.add('cheek', B[0], RESIN, 'g', insts=[(B[1], 'g')], dens=.7, keep=True, umin=5, imp=.7); s.add('brow', beam(.30, .90, .30, .80, -.492, .492, sq=3, amp=.02, seed=12, freq=5), FLESH, 'g', dens=.7, keep=True, umin=5, imp=.7)
    s.add('sill', beam(.30, 1.10, -1.5, -.62, -.30, .30, sq=4, amp=.012, seed=13), FLESH, 'g', dens=.6, keep=True, umin=5, imp=.6)
    p = Path([(.46, 0, -.17), (.94, 0, -.17)], (0, 0, 1), straight=True); w = .23; k = 1.75
    gl = sweep(p, [(-.02, 0), (0, w * .5), (.3, w * .85), (.8, w * .92), (1.0, w * 1.02), (1.10, w * 1.20), (1.08, w * 1.42), (.90, w * 1.5), (.3, w * 1.3), (-.03, w * .7), (-.04, 0)], ry=k, xs=lambda a, t: 1 + .03 * np.sin(6 * a) + .015 * np.sin(13 * a)); M = S.meat(k=1.7, tone=('#5a2030', '#b86f68'), fold=40, amp=.004)
    def gm(c):
        r = M(c); q = np.interp(c.v, gl.kv, np.arange(len(gl.kv))); dk = smooth(4.2, 2.0, q); r['col'] = mix(r['col'], S.srgb('#14060a'), dk * .8); g = smooth(2.6, .8, q); r['col'] = mix(r['col'], S.srgb(S.LIME) * .6, g); r['emis'] = r['emis'] + g[..., None] * .9 * S.srgb(S.LIME); return r
    s.add('gullet', gl, gm, 'g', dens=1.0, keep=True, split=0, imp=1.8); tt = []
    for i in range(9): a = np.pi * (.04 + .92 * i / 8); b = V(.95, np.cos(a) * w * 1.22, -.17 + np.sin(a) * w * 1.22 * k); L = .13 + .05 * np.sin(a); tt += [(b, b + V(.02, -np.cos(a) * L, -np.sin(a) * L * 1.3), .026)]
    for i in range(5): a = -np.pi * (.15 + .7 * i / 4); b = V(.95, np.cos(a) * w * 1.22, -.17 + np.sin(a) * w * 1.22 * k); tt += [(b, b + V(.03, -np.cos(a) * .08, .15), .026)]
    F_ = [spike(b, t, r, bend=(.03, 0, 0), sink=.03) for b, t, r in tt]; s.add('fang', F_[0], HORN, 'g', insts=[(f, 'g') for f in F_[1:]], dens=1.2, split=0)
    ck = lambda g: body(lambda p, q: np.stack(np.broadcast_arrays(.94 + .12 * np.asarray(p, float), g * (.40 + 0 * np.asarray(p, float)) + np.asarray(q, float), .60 - 1.3 * np.asarray(p, float)), -1), (0, 0, 0)); H = [plate(ck(g), a, b, -.105, .105, thick=.05, lift=.0, curl=.03, keel=.02, wave=.012, wide=SHIELD, seed=80 + i) for g in (-1, 1) for i, (a, b) in enumerate(((0, .5), (.38, .98)))]
    s.add('guard', H[0], TEAM(.36, .62, 1.2), 'g', insts=[(H[2], 'g')], dens=1.0, keep=True); s.add('guardP', H[1], DARK, 'g', insts=[(H[3], 'g')], dens=1.0); s.add('lamp', lumpy(ovoid((.72, 0, 1.45), .085, .21, (.1, 0, 1)), .005, 10, 2), S.hue(S.egg_mat(tone=('#7f9a2c', '#dff28a'), glow=1.1, k=.8), (.9, 1.05, .6)), 'g', dens=1.4, keep=True, split=0)
    # growing: eggs on the first courses; hoops and skin over the next; then the last course with its cap still in cocoon
    eggs(s, [((-.2, -.15, .31), .085, (.2, 0, 1)), ((.08, .1, .32), .08, (0, .3, 1)), ((.28, -.22, .30), .075, (.3, -.2, 1)), ((-.28, .26, .30), .07, (-.3, 0, 1)), ((.32, .30, .29), .06, (.2, .2, 1)), ((-.02, -.36, .29), .06, (0, -.3, 1))], '1', 'seed', dens=.9); horns(s, [((x, y, .15), (x * 1.04, y * 1.03, .62), .032, (0, 0, 0)) for x in (-.42, .42) for y in (-.42, .42)], '1', 'peg', split=0)
    hp = lambda y: tube([(-.47, y, .1), (-.48, y, .62), (-.30, y, .97), (0, y, 1.06), (.30, y, .97), (.48, y, .62), (.47, y, .1)], .034, taper=1.0, up=(0, 1, 0)); s.add('hoop', hp(-.42), HORN, '2', insts=[(hp(y), '2') for y in (-.14, .14, .42)], dens=.7, split=0, keep=True)
    s.add('skin', beam(-.455, .455, .50, 1.03, -.47, .47, sq=3, amp=.018, seed=8, freq=5), S.film_mat(cell=.3), '2', dens=.6, imp=.6, keep=True); s.add('cocoon', beam(-.30, .47, .95, 1.16, .10, .49, sq=2.6, amp=.02, seed=9, freq=6), S.film_mat(cell=.2, light=.3), '3', dens=.7, imp=.8)
    return s
ALL = {'chitin-dam': dam}
if __name__ == '__main__': go(ALL)
