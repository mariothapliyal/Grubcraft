"""The Chitin Span kit: every piece of the game's bridge kit, grown instead of carpentered.   bridge.py OUT [size]
One lane is 1 x 1 along y (z in the game), deck top 0.28, rails on +x from 0.505 out, piers one lane wide with their top at 0.10.
Level 1 is plain (insect legs, sinew ropes), level 2 ribbed (hoops and braces, chitin rails), level 3 rooted (carapace piers with prows)."""
from works_parts import *
TOP = .28; REACH = dict(s=-.6, m=-1.1, t=-1.7)
NAMES = {'4': '', '1': '_stage1', '2': '_stage2', '3': '_stage3', 'D': '_damaged', 'a': '_deck_a', 'b': '_deck_b', 'c': '_deck_c', 'x': '_deck_broken', 'y': '_deck_burnt', 'S': '_stringer', 'P': '_rail_post', 'R': '_rail', 'r': '_rail_rope', 'L': '_lantern_post', 'A': '_abutment'}
PIER = {}
for i, l in enumerate('123'):
    for j, h in enumerate('smt'): c = 'efghijklmno'[i * 3 + j]; PIER[l + h] = c; NAMES[c] = f"_pier_l{l}_{dict(s='short', m='mid', t='tall')[h]}"
CUT = dict(s='u', m='v', t='w')
for h, c in CUT.items(): NAMES[c] = f"_cutwater_{dict(s='short', m='mid', t='tall')[h]}"

def span():
    s = S.Structure('chitin-span', 'wall', far=.7, budget=(4000, 1300, 380, 110)); s.names = NAMES; s.pieces = 6
    for k in 'abcxy': s.budgets[k] = (1600, 520, 150, 44)
    for k in 'SR': s.budgets[k] = (500, 180, 70, 24)
    for k in 'PrL': s.budgets[k] = (600, 200, 70, 30)
    for k in 'A' + 'efghijklm': s.budgets[k] = (1800, 640, 200, 72)
    for k in 'uvw': s.budgets[k] = (900, 300, 100, 36)
    # ---- the deck: gut stretched over the tendons, cross plates laid on it like an armadillo's back
    bed = lambda seed, dip=None: beam(-.5, .5, .165, .262, sq=9, amp=.0, seed=seed, top=dip); hole = lambda x, y: .06 * smooth(.30, .12, np.hypot(x + .08, (y - .05) * 1.1))
    s.add('bed', bed(1), FLESH, 'abc4', dens=.6, imp=.5, keep=True, insts=[(bed(1), 'D')]); s.add('bedx', bed(2, hole), S.crack(FLESH, 4, size=.2, wide=.010, seep=.25), 'x', dens=.7, imp=.7, keep=True); s.add('bedy', bed(3, lambda x, y: .02 + .5 * hole(x, y)), CHAR(FLESH), 'y', dens=.6, imp=.6, keep=True)
    fp = lambda x0, x1, y0, y1, k, **kw: floor_plate(x0, x1, y0, y1, TOP, th=.046, seed=k, side=-.011, warp=scallop(*WARP[k // 10]), **kw); WARP = [(.075, 1), (.05, 2), (-.05, 2)]          # each plate rides 2 cm over the next
    a = [(-.5, .5, -.50, -.165), (-.5, .5, -.170, .175), (-.5, .5, .170, .50)]
    b = [(-.5, .13, -.50, -.13), (.10, .5, -.50, -.22), (.10, .5, -.225, .15), (-.5, .13, -.135, .22), (-.5, .06, .215, .50), (.04, .5, .145, .50)]
    c = [(-.5, -.02, -.50, .02), (-.04, .5, -.50, -.10), (-.04, .5, -.105, .26), (-.5, -.02, .015, .50), (-.04, .5, .255, .50)]
    A, B, C = ([fp(*q, 10 * k + i) for i, q in enumerate(L)] for k, L in enumerate((a, b, c)))
    s.add('plateA', A[0], FLOOR, 'a4', insts=[(A[2], 'a4'), (B[3], 'b'), (C[1], 'c'), (C[4], 'c')], dens=1.0, keep=True); s.add('plateB', A[1], S.hue(FLOOR, (1.12, 1.04, .96)), 'a4', insts=[(B[0], 'b'), (B[2], 'b'), (C[2], 'c')], dens=1.0, keep=True)
    s.add('plateC', B[1], S.hue(FLOOR, (.80, .74, .74)), 'b', insts=[(B[4], 'b'), (B[5], 'b'), (C[0], 'c'), (C[3], 'c')], dens=1.0, keep=True)
    XF = S.crack(FLOOR, 3, size=.22, wide=.008, seep=.2); s.add('plateX', A[0], XF, 'xD', cut=None, insts=[(A[1], 'xD', (None, jag(2, .33, .12))), (A[1], 'x', (jag(3, .74, .10), None)), (A[2], 'xD', (jag(5, .30, .12), None))], dens=1.0, keep=True)
    Y = [fp(-.5, .5, -.50, -.165, 1), fp(-.5, -.20, -.17, .175, 2, crown=.02), fp(.16, .5, -.17, .175, 3, crown=.02), fp(-.5, .22, .17, .5, 4, crown=.01)]; s.add('plateY', Y[0], CHAR(FLOOR), 'y', insts=[(f, 'y') for f in Y[1:]], dens=1.0, keep=True)
    lace = lambda y, x0, x1, k: tube([(x0, y - .03, TOP - .022), ((x0 * 2 + x1) / 3, y + .028, TOP + .002), ((x0 + 2 * x1) / 3, y - .025, TOP + .002), (x1, y + .03, TOP - .022)], .010, taper=.8)
    s.add('lace', lace(-.168, -.36, .02, 1), S.root_mat(.15), 'a4', insts=[(lace(.172, .05, .42, 2), 'a4'), (lace(-.13, -.4, -.05, 3), 'b'), (lace(.218, -.40, -.02, 4), 'b'), (lace(.02, -.42, -.1, 5), 'c'), (lace(.255, .06, .42, 6), 'c'), (lace(-.168, -.36, .02, 7), 'x')], dens=1.0, split=0, imp=.5)
    # ---- under it: two tendons as thick as a man's leg
    st = lambda x: lambda u, v: beam(-.062, .062, .093, .200, sq=2.3)(u, v) * np.array([1, 1, 1.0]) + V(x, 0, 0); s.add('tendon', st(0), S.root_mat(.10), 'S', insts=[(st(-.3), '234D'), (st(.3), '234D')], dens=.8, umin=4, keep=True)
    rg = lambda x, y: sweep(Path([(x, y - .035, .147), (x, y + .035, .147)], (1, 0, 0), straight=True), [(0, 0), (.02, .064), (.5, .072), (.98, .064), (1, 0)], ry=.86); s.add('ring', rg(0, -.25), HORN, 'S', insts=[(rg(0, .25), 'S')] + [(rg(x, y), '24D') for x in (-.3, .3) for y in (-.25, .25)], dens=.8, split=0, imp=.4)
    # ---- the edge: a leg that grips the deck and curls up to hold the rail
    XR = .55
    def post(y=0): return sweep(Path([(.52, y, .03), (.600, y, .12), (.585, y, .32), (.552, y, .52), (.553, y, .70), (.575, y, .86)], (0, 1, 0)), [(0, 0), (.02, .030), (.14, .050), (.26, .040), (.36, .036), (.44, .046), (.50, .034), (.70, .027), (.90, .015), (1, 0)])
    foot = lambda y=0: spike(V(.60, y, .12), V(.50, y, .06), .034, bend=(0, 0, -.02)); s.add('post', post(), S.shell(k=1.1), 'P', insts=[(post(-.5), '4D')], dens=1.0, keep=True, umin=4, split=0); s.add('grip', spike(V(.585, -.03, .13), V(.515, -.13, .10), .026, bend=(.02, 0, -.02)), HORN, 'PL', insts=[(spike(V(.585, .03, .13), V(.515, .13, .10), .026, bend=(.02, 0, -.02)), 'PL')], dens=1.0, split=0)
    s.add('thorn', spike(V(.58, 0, .30), V(.655, 0, .40), .020, bend=(0, 0, -.015)), HORN, 'PL', insts=[(spike(V(.555, 0, .50), V(.625, 0, .60), .016, bend=(0, 0, -.012)), 'P')], dens=1.0, split=0)
    # ropes of sinew (level 1); a jointed chitin rail with hanging scutes (levels 2 and 3)
    s.add('rope', strand(XR, .665, .021, .075), S.root_mat(.12), 'r4', insts=[(strand(XR, .455, .016, .05), 'r4'), (strand(XR, .665, .021, .075), 'D', (None, jag(1, .38, .03)))], dens=1.0, keep=True, umin=3, split=0); tie = lambda y, z0, z1: tube([(XR, y, z0), (XR + .012, y + .02, (z0 + z1) / 2), (XR, y, z1)], .009, taper=1.0)
    s.add('tie', tie(-.25, .62, .41), S.root_mat(.1), 'r4', insts=[(tie(0, .595, .40), 'r4'), (tie(.25, .62, .41), 'r4')], dens=1.0, split=0, imp=.5)
    rl = beam(XR - .034, XR + .034, .625, .695, sq=2.4, shape=lambda y, z: .010 * np.cos(2 * np.pi * y) + .010); s.add('rail', rl, S.shell(k=1.0), 'R', dens=1.0, keep=True, umin=4)
    cl = lambda y, w=.05: sweep(Path([(XR - .003, y - w, .660), (XR - .003, y + w, .660)], (1, 0, 0), straight=True), [(0, 0), (.02, .034), (.35, .045), (.8, .049), (.97, .043), (1, 0)]); s.add('collar', cl(-.30), S.shell(k=1.0), 'R', insts=[(cl(.02), 'R'), (cl(.33), 'R')], dens=1.0, split=0, imp=.7)
    FB = body(lambda p, q: np.stack(np.broadcast_arrays(XR + .024 + .02 * np.sin(3 * np.asarray(p, float)), np.asarray(q, float), .64 - .34 * np.asarray(p, float)), -1), (-5, 0, .5)); sc = lambda y0, y1, d, k: plate(FB, .0, d, y0, y1, thick=.030, lift=0, curl=.018, keel=.008, wide=SHIELD, wave=.012, seed=k)
    s.add('scute', sc(-.47, -.17, 1.0, 1), TEAM(.34, .62, 1.0), 'R', insts=[(sc(-.15, .17, .9, 2), 'R'), (sc(.19, .47, 1.04, 3), 'R')], dens=1.1, keep=True, imp=1.5)
    # ---- the lantern post: a stalk leaning out over the water with a lit sac on it
    lp = sweep(Path([(.52, 0, .03), (.60, 0, .14), (.575, 0, .45), (.575, 0, .80), (.62, 0, 1.08), (.70, 0, 1.24), (.78, 0, 1.24), (.82, 0, 1.17)], (0, 1, 0)), [(0, 0), (.015, .034), (.08, .056), (.16, .044), (.34, .038), (.40, .050), (.46, .036), (.70, .027), (.92, .017), (1, 0)]); s.add('stalk', lp, S.shell(k=1.1), 'L', dens=1.0, keep=True, umin=4)
    s.add('sac', lumpy(ovoid((.82, 0, 1.055), .070, .20, (0, 0, -1), .55), .005, 12, 3), S.hue(S.egg_mat(tone=('#7f9a2c', '#dff28a'), glow=1.1, k=.7), (.9, 1.05, .6)), 'L', dens=1.6, keep=True, imp=1.6); hk = lambda a: spike(V(.82 + .02 * np.cos(a), .02 * np.sin(a), 1.17), V(.82 + .078 * np.cos(a), .078 * np.sin(a), 1.02), .012, bend=(.04 * np.cos(a), .04 * np.sin(a), 0)); s.add('hook', hk(0), HORN, 'L', insts=[(hk(a), 'L') for a in (1.57, 3.14, 4.71)], dens=1.0, split=0)
    # ---- the bank: a fat root of resin and swallowed rubbish under the first tile
    s.add('mound', lumpy(beam(-.5, .5, -.55, .088, sq=5, amp=.016, seed=4, freq=3), .0, 3), RESIN, 'A1', dens=.8, keep=True, imp=.7); hs = lambda x0, y0, z0, x1, y1, z1, r: tube([(x0, y0, z0), ((x0 + x1) / 2, (y0 + y1) / 2 + .05, max(z0, z1) + .02), (x1, y1, z1)], r, taper=.7)
    s.add('vein', hs(-.44, -.5, .02, .40, -.50, -.30, .055), S.root_mat(.2), 'A1', insts=[(hs(.44, .5, .0, -.42, .50, -.33, .055), 'A1'), (hs(-.2, -.5, .02, .1, .5, .03, .035), '1')], dens=.8, split=0)
    F = body(lambda p, q: np.stack(np.broadcast_arrays(np.asarray(q, float), -.49 + 0 * np.asarray(q, float), .06 - .55 * np.asarray(p, float)), -1), (0, 0, -.2)); G_ = body(lambda p, q: F(p, q) * np.array([-1, -1, 1]), (0, 0, -.2)); pl = lambda B, a, b, c, d, k: plate(B, a, b, c, d, thick=.05, curl=.03, wide=SHIELD, wave=.02, seed=k)
    s.add('bankplate', pl(F, .0, .8, -.46, -.06, 1), PLAIN, 'A', insts=[(pl(F, .1, .95, .02, .44, 2), 'A'), (pl(G_, .02, .85, -.40, .05, 3), 'A'), (pl(G_, .06, .9, .08, .47, 4), 'A')], dens=.9, imp=1.0)
    eggs(s, [((-.2, -.1, .13), .075, (.2, 0, 1)), ((.05, .12, .12), .07, (0, .3, 1)), ((.22, -.2, .12), .065, (.3, -.2, 1)), ((-.3, .25, .11), .06, (-.3, 0, 1)), ((.32, .22, .11), .055, (.2, .2, 1))], '1', 'seed', dens=1.0); horns(s, [((x, y, .05), (x * 1.06, y * 1.04, .40), .026, (0, 0, 0)) for x in (-.44, .44) for y in (-.42, .42)], '1', 'peg', split=0)
    # ---- piers
    J = {}
    for h in 'mst': pier(s, h, REACH[h], J)
    for n, (f, m, l, I, kw) in J.items(): s.add(n, f, m, l, insts=I, **kw)          # short, mid and tall share their texture
    cage_(s); return s

def cage_(s):
    """Building stages of a tile: legs and tendons under bent ribs and a skin, then half its plates laid."""
    rb = lambda y: tube([(-.48, y, .16), (-.25, y, .245), (0, y, .262), (.25, y, .245), (.48, y, .16)], .022, taper=1.0); s.add('rib', rb(-.42), HORN, '2', insts=[(rb(y), '2') for y in (-.21, 0, .21, .42)], dens=.8, split=0)
    s.add('skin', beam(-.49, .49, .19, .235, sq=8, amp=.007, seed=8), S.film_mat(cell=.18), '2', dens=.7, imp=.5, keep=True); s.add('bed3', beam(-.5, .5, .165, .258, sq=9), FLESH, '3', dens=.5, imp=.5, keep=True)
    s.add('plate3', floor_plate(-.5, .5, -.5, -.165, TOP, .044, 3), FLOOR, '3', insts=[(floor_plate(-.5, .5, -.17, .175, TOP, .044, 4), '3', (None, jag(4, .45, .08)))], dens=.8, keep=True); s.add('cocoon', beam(-.03, .5, .262, .34, .17, .5, sq=3, amp=.016, seed=9, freq=9), S.film_mat(cell=.14, light=.3), '3', dens=.8, imp=.8)

def pier(s, h, z, J):
    d = -z; ks = dict(s=.80, m=1.0, t=1.18)[h]; e = {k: PIER[k + h] for k in '123'}; whole = '234D' if h == 'm' else ''; L12 = e['1'] + e['2'] + whole
    
    def I(n, f, m, l, insts=(), **kw):
        if n in J: J[n][3].extend([(f, l), *insts])
        else: J[n] = (f, m, l, list(insts), kw)
    # legs: two pairs of insect legs braced fore and aft from a knuckle under the deck
    th, sh, cw = [], [], []
    for x in (-.27, .27):
        for g in (-1, 1): hip = V(x, g * .03, .035); kn = V(x + .02 * g, g * .235 * ks, -.02 - .12 * d); ft = V(x, g * .20 * ks, z + .16); tip = V(x, g * .27 * ks, z); th.append(limb([hip, (hip + kn) / 2 + V(0, 0, .035), kn], .060, .046)); sh.append(limb([kn + V(0, -g * .012, .03), (kn + ft) / 2 + V(0, -g * .055 * ks, 0), ft], .052, .030)); cw.append(spike(ft + V(0, 0, .03), tip, .032, bend=(0, -g * .03, 0)))
    I('thigh', th[0], S.shell(k=1.2), L12, insts=[(f, L12) for f in th[1:]], dens=.9, umin=4, keep=True, split=0); I('shin', sh[0], S.shell(k=1.2, tone=S.K.BLACKENED), L12, insts=[(f, L12) for f in sh[1:]], dens=.8, umin=3, keep=True); I('claw', cw[0], HORN, L12, insts=[(f, L12) for f in cw[1:]], dens=.8, split=0)
    cap = lambda: move(beam(-.052, .052, .0, .098, sq=2.6, amp=.010, seed=2, freq=7), ('z', 90)); I('cap', cap(), FLESH, L12, dens=.8, keep=True, umin=4, imp=.8)
    # level 2: hoops of horn down the legs, crossed sinews, a team-marked shield on each side
    zz = np.linspace(-.12 - .12 * d, z + .22, dict(s=2, m=3, t=4)[h]); l2 = e['2']
    hoop = lambda q: sweep(Path([(x, y, q) for x, y in ((-.5, .19 * ks), (-.3, .24 * ks), (0, .25 * ks), (.3, .24 * ks), (.5, .19 * ks))], (0, 0, 1)), [(0, 0), (.002, .030), (.5, .036), (.998, .030), (1, 0)])
    hp = [f for q in zz for f in (hoop(q), move(hoop(q), ('z', 180)))]; I('hoop', hp[0], HORN, l2, insts=[(f, l2) for f in hp[1:]], dens=.7, split=0, umin=3, imp=.8)
    X_ = [tube([(a * .27, y, -.05 - .08 * d), (0, y * 1.25, (z - .05) / 2), (-a * .27, y, z + .2)], .024, taper=1.0) for y in (-.21 * ks, .21 * ks) for a in (-1, 1)]; I('brace', X_[0], S.root_mat(.15), l2, insts=[(f, l2) for f in X_[1:]], dens=.7, split=0, umin=3)
    W = lambda g: body(lambda p, q: np.stack(np.broadcast_arrays(g * np.asarray(q, float), -g * (.235 * ks + .05 * np.sin(np.pi * np.asarray(p, float))), .07 - (d * .55 + .02) * np.asarray(p, float)), -1), (0, 0, -.2)); sp = lambda g, a, b, k: plate(W(g), 0, 1, a, b, thick=.045, lift=.02, curl=.03, wide=SHIELD, keel=.02, wave=.012, seed=k); I('shield', sp(1, -.46, -.02, 1), TEAM(.30, .55, 1.4), l2, insts=[(sp(1, .02, .46, 2), l2), (sp(-1, -.46, -.02, 3), l2), (sp(-1, .02, .46, 4), l2)], dens=.8, keep=True)
    # level 3: a rooted carapace, bands of shell round a solid core, the same from lane to lane
    l3 = e['3']; wd = lambda t: .30 + .10 * smooth(0, 1, t); core_ = beam(-.27, .27, z, .100, sq=3.2, shape=lambda y, q: 0 * y); wide = lambda y, q: (np.sign(1) * 0) ; f0 = move(core_, ('z', 90)); I('core', f0, S.crack(FLESH, 9, size=.5, seep=.1), l3, dens=.45, keep=True, umin=4, imp=.5)
    n = dict(s=2, m=3, t=4)[h]; q = np.linspace(.06, z + .02, n + 1); R_ = []
    for g in (-1, 1):
        for i in range(n):
            a, b = q[i], q[i + 1] - .05; B = body(lambda p, t, a=a, b=b, g=g, i=i: np.stack(np.broadcast_arrays(g * np.asarray(t, float), -g * (.275 + .085 * (i + np.asarray(p, float)) / n), a + (b - a) * np.asarray(p, float)), -1), (0, 0, -.3)); R_ += [plate(B, 0, 1, -.505, .505, thick=.055, lift=.0, curl=.028, keel=0, wave=.010, seed=i + 3 * (g > 0), edge=.04)]
    I('band', R_[0], S.shell(k=1.6, team=S.band(.36, .60, .03)), l3, insts=[(f, l3) for f in R_[n:n + 1]], dens=.8, keep=True); I('bandp', R_[1], PLAIN, l3, insts=[(f, l3) for f in R_[2:n] + R_[n + 1:]], dens=.8, keep=True)
    I('toe', *(lambda T: (T[0], HORN, l3))([spine((x, g * .34, z + .13), (x + .02, g * .41, z - .02), .05) for x in (-.33, 0, .33) for g in (-1, 1)]), insts=[(spine((x, g * .34, z + .13), (x + .02, g * .41, z - .02), .05), l3) for x in (-.33, 0, .33) for g in (-1, 1)][1:], dens=.8, split=0)
    # the prow: a keeled beak of shell that splits the current
    c = CUT[h]; n = dict(s=2, m=3, t=4)[h]
    def prow(u, v):
        u, v = np.broadcast_arrays(np.asarray(u, float), np.asarray(v, float)); a = (np.mod(u, 1.0) - .5) * 2; t = clamp((v - .03) / .94); k = np.minimum(smooth(0, .03, v), smooth(0, .03, 1 - v)); saw = np.mod(t * n * .999, 1.0); out_ = (.36 + .19 * t ** 1.4) * (1 + .10 * saw ** 2); hw = (.265 + .10 * t) * (1 + .06 * saw ** 2); w = np.abs(a); x = np.where(w > .72, 0.0, out_ * (1 - (w / .72) ** 1.35)); y = np.sign(a) * hw * np.where(w > .72, (1 - w) / .28, 1.0) * np.minimum(1, (w / .72)) ** .8
        return np.stack([.12 + (x - .12) * k, y * k, .045 + (z - .045) * t], -1)
    prow.kv = np.unique(np.r_[0, .03, [.03 + .94 * (i + e) / n for i in range(n) for e in (0, .5, .97)], .97, 1]); I('prow', prow, S.shell(k=1.5), c, dens=.8, keep=True, umin=4, imp=1.6)
    K_ = [spike(V(.36 + .19 * t ** 1.4, 0, .04 + (z - .04) * t), V(.60, 0, .13 + (z - .04) * t), .055, bend=(.03, 0, -.03), flat=.6) for t in np.linspace(.10, .80, n)]; I('ram', K_[0], HORN, c, insts=[(f, c) for f in K_[1:]], dens=.9, split=0, keep=True)

ALL = {'chitin-span': span}
if __name__ == '__main__': go(ALL)
