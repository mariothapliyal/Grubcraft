"""The Resin Ramp kit: a deck 5 wide and 1 deep, top at 0.30, modelled flat; the game tilts each piece to the slope.
Up the slope is +z in the game (-y while modelling). Kerbs and posts stand from x 2.50 out, clear of the deck.   ramp.py OUT [size]"""
from works_parts import *
TOP = .30; NAMES = {'4': '', 'a': '_deck_a', 'b': '_deck_b', 'x': '_deck_broken', 'w': '_deck_withered', '1': '_footing', '2': '_frame', 'f': '_foot', 'h': '_head', 'k': '_kerb', 'p': '_kerb_post', 'u': '_buttress'}
DRY = lambda m: S.hue(S.crack(m, 6, size=.26, wide=.012, seep=.0, soot=.3), (.62, .66, .70), .25)

def pavement(seed, y0, y1, rows, x0=-2.5, x1=2.5, n=5, top=TOP, gap=.02, miss=(), drop=lambda x, y: 0.0):
    """Shells trodden into the resin: uneven, bowed, resin showing between them, straight at the ends of the tile."""
    g = np.random.default_rng(seed); o = []; ye = np.linspace(y0, y1, rows + 1); ye[1:-1] += g.uniform(-.04, .04, rows - 1)
    for r in range(rows):
        k = n + (r + seed) % 2; xe = np.linspace(x0, x1, k + 1); xe[1:-1] += g.uniform(-.17, .17, k - 1)
        for i in range(k):
            if (r, i) in miss: continue
            a, b = xe[i] + gap * .6, xe[i + 1] - gap * .6; c, d = ye[r] + gap * (.35 if r else .15), ye[r + 1] - gap * (.35 if r < rows - 1 else .15); xm = (a + b) / 2; t = top - drop(xm, (c + d) / 2)
            w = lambda x, y, xm=xm, h=(b - a) / 2, s=g.uniform(-.09, .09): s * np.cos(np.pi / 2 * clamp((x - xm) / h, -1, 1)) * (1 - smooth(.36, .49, np.abs(y)))
            o.append(floor_plate(a, b, c, d, t, th=.07, seed=seed * 31 + 7 * r + i, side=-.012, crown=.012, wave=.022, warp=w, wide=lambda t, e=g.uniform(.25, .5), q=g.uniform(2.6, 4.5), z=g.uniform(-.12, .12): 1.02 - e * np.abs(2 * t - 1) ** q + z * (t - .5)))
    return o

def ramp():
    s = S.Structure('resin-ramp', 'wall', far=.8, budget=(7000, 2400, 700, 190)); s.names = NAMES; s.pieces = 8
    for k in 'abxw12': s.budgets[k] = (4000, 1400, 420, 120)
    for k in 'fh': s.budgets[k] = (5000, 1700, 500, 140)
    for k in 'kpu': s.budgets[k] = (1200, 420, 130, 40)
    GL = S.hue(RESIN, (.86, .80, .76), .10)
    # ---- decks
    bd = lambda k, top=None: beam(-2.5, 2.5, .10, .288, sq=12, amp=.016, seed=k, freq=3, top=top); hole = lambda x, y: .10 * smooth(.42, .15, np.hypot((x + .7) * .8, y - .05)) + .08 * smooth(.32, .12, np.hypot(x - 1.35, y + .12))
    s.add('resin', bd(1), GL, 'a4', insts=[(bd(2), 'b')], dens=.75, keep=True, umin=6, imp=.8); s.add('resinx', bd(3, hole), S.crack(GL, 4, size=.35, wide=.012, seep=.15), 'x', dens=.7, keep=True, umin=6, imp=1.0); s.add('resinw', bd(4, lambda x, y: .02 + .5 * hole(-x, y)), DRY(RESIN), 'w', dens=.6, keep=True, umin=6, imp=.9)
    A, B = pavement(1, -.5, .5, 2), pavement(2, -.5, .5, 3, n=4); X = pavement(1, -.5, .5, 2, miss=((0, 2), (1, 1), (0, 4))); W = pavement(2, -.5, .5, 3, n=4, miss=((1, 1), (2, 3), (0, 0)), drop=lambda x, y: .012)
    F1, F2, F3 = FLOOR, S.hue(FLOOR, (1.14, 1.04, .94)), S.hue(FLOOR, (.78, .72, .74))
    for i, m in enumerate((F1, F2, F3)): s.add(f'shell{i}', A[i], m, 'a4', insts=[(f, 'a4') for f in A[i + 3::3]] + [(f, 'b') for f in B[i::3]], dens=.95)
    s.add('shellx', X[0], S.crack(F1, 3, size=.24, wide=.009, seep=.2), 'x', insts=[(f, 'x', c) for f, c in zip(X[1:], (None, (None, jag(3, .7, .15)), None, (jag(4, .3, .15), None), None, None, None, None))], dens=.9, keep=True); s.add('shellw', W[0], DRY(F2), 'w', insts=[(f, 'w') for f in W[1:]], dens=.8, keep=True)
    # under the deck: two bent ribs and their knuckles
    ub = lambda y: tube([(-2.44, y, .12), (-1.5, y, -.02), (0, y, -.07), (1.5, y, -.02), (2.44, y, .12)], .075, taper=1.0, wob=.05); s.add('under', ub(-.3), HORN, 'abxw42', insts=[(ub(.3), 'abxw42')], dens=.6, keep=True, split=1, umin=4)
    # ---- going up
    hb = lambda x, y, r, h, k: lumpy(lathe([(0, h), (r * .5, h * .9), (r * .85, h * .5), (r, .04), (r, -.06), (0, -.07)], (x, y), 2.4, lobes(k, .08)), .02, 5, k, 2); g = np.random.default_rng(5); H = [hb(-2.0 + i * 1.0 + g.uniform(-.08, .08), g.uniform(-.08, .08), g.uniform(.46, .54), g.uniform(.20, .30), i) for i in range(5)]
    s.add('heap', H[0], RESIN, '1', insts=[(f, '1') for f in H[1:]], dens=.8, keep=True, umin=5); eg = []
    for i in range(5): eg += clutch((-2.0 + i, .02 * i, .24), .062, 4, i, rise=.4)
    eggs(s, eg, '1', 'seed', dens=.9); horns(s, [((x, y, .0), (x * 1.02, y * 1.02, .42), .030, (0, 0, 0)) for x in (-2.45, -1.5, -.5, .5, 1.5, 2.45) for y in (-.42, .42)], '1', 'peg', split=0)
    roots(s, [(-2.4, .1, 70), (-1.0, -.2, -60), (.55, .1, 110), (1.5, -.15, -80), (2.3, .2, 60)], '1', r=.045, reach=.25)
    ln = lambda y: tube([(-2.46, y, .19), (-1.2, y, .235), (0, y, .245), (1.2, y, .235), (2.46, y, .19)], .042, taper=1.0); s.add('lath', ln(-.44), HORN, '2', insts=[(ln(y), '2') for y in (-.15, .15, .44)], dens=.6, split=0, keep=True)
    cr = lambda x: tube([(x, -.49, .17), (x + .04, 0, .20), (x, .49, .17)], .035, taper=1.0); s.add('cross', cr(-2.2), S.root_mat(.15), '2', insts=[(cr(x), '2') for x in (-1.45, -.7, 0, .75, 1.5, 2.25)], dens=.8, split=0); sk = lambda x0, x1, k: beam(x0, x1, .165, .20, -.47, .47, sq=6, amp=.006, seed=k); s.add('skin', sk(-2.4, -.75, 1), S.film_mat(cell=.24), '2', insts=[(sk(-.6, .95, 2), '2'), (sk(1.1, 2.4, 3), '2')], dens=.7, imp=.6)
    # ---- the toe: spat resin that has run out over the ground and set, its last edge under the soil
    toe = lambda x, y: .20 * smooth(.50, 1.0, y + .06 * np.sin(3.1 * x) + .04 * np.sin(7 * x + 1)) - .06 * np.exp(-((y - .34 - .05 * np.sin(2.3 * x)) / .10) ** 2); s.add('toe', beam(-2.58, 2.58, -.28, .288, -1.0, 1.0, sq=10, amp=.02, seed=6, freq=3, top=toe), GL, 'f', dens=.75, keep=True, umin=6, imp=1.0)
    P = pavement(3, -1.0, .22, 3); 
    for i in (0, 1): s.add(f'toeshell{i}', P[i], (F1, F2)[i], 'f', insts=[(f, 'f') for f in P[i + 2::2]], dens=.8, keep=True)
    cl = lambda x, d: spike(V(x, .62, .24), V(x + d, 1.0, -.06), .075, bend=(0, .05, .10), sink=.05); s.add('toeclaw', cl(-2.1, -.1), HORN, 'f', insts=[(cl(x, d), 'f') for x, d in ((-1.25, .05), (-.4, -.06), (.45, .08), (1.3, -.04), (2.1, .1))], dens=.8, split=0)
    sd = lambda x: spike(V(x * 2.62, .15, .05), V(x * 2.78, .05, .95), .10, bend=(x * .10, 0, 0), sink=.1); s.add('gatehorn', sd(1), S.horn(k=1.8), 'fh', insts=[(sd(-1), 'fh')], dens=.9, split=0, keep=True)
    # ---- the head: the resin hooks itself over the cliff's edge
    lip = lambda x, y: -.05 * np.exp(-((y + .62) / .07) ** 2); s.add('brow', beam(-2.5, 2.5, .02, .288, -.75, .75, sq=10, amp=.018, seed=7, freq=3, top=lip), GL, 'h', dens=.75, keep=True, umin=6, imp=1.0); P = pavement(4, -.50, .75, 3)
    for i in (0, 1): s.add(f'headshell{i}', P[i], (F1, F3)[i], 'h', insts=[(f, 'h') for f in P[i + 2::2]], dens=.8, keep=True)
    hk = lambda x, k: spike(None, None, .08, pts=[V(x, -.45, .10), V(x + .02 * k, -.66, .16), V(x + .03 * k, -.82, .06), V(x + .02 * k, -.86, -.34)]); s.add('hook', hk(-2.2, 1), HORN, 'h', insts=[(hk(x, k), 'h') for x, k in ((-1.35, -1), (-.5, 1), (.4, -1), (1.3, 1), (2.2, -1))], dens=.8, split=0)
    lg = lambda x, y: spike(None, None, .085, pts=[V(x, y, .12), V(x * 1.02, y + .10, -.10), V(x * 1.0, y + .06, -.36), V(x * .97, y - .06, -.60)]); s.add('strut', lg(-2.0, .3), S.shell(k=1.4), 'h', insts=[(lg(x, y), 'h') for x, y in ((-.7, .4), (.7, .3), (2.0, .4))], dens=.7, split=0)
    # ---- the kerb: a low rail of flesh and shells; every second row a horned post in the side's colours
    kb = lambda f, g: f if g > 0 else move(f, ('z', 180)); FK = body(lambda p, q: np.stack(np.broadcast_arrays(2.74 + .03 * np.asarray(p, float), np.asarray(q, float), .66 - .62 * np.asarray(p, float)), -1), (2.5, 0, .3))
    cp = beam(2.515, 2.735, -.05, .56, sq=3.0, amp=.012, seed=8, freq=5); s.add('rail', cp, S.meat(k=1.7, tone=('#3f1c26', '#8a4c4a'), fold=30), 'k4', insts=[(kb(cp, -1), '4')], dens=.8, keep=True, umin=5, imp=.8); q = [plate(FK, 0, 1, a, b, thick=.05, lift=.01, side=.012, curl=.03, keel=.018, wave=.012, wide=lambda t: 1.05 - .30 * smooth(.55, 1, t), seed=i) for i, (a, b) in enumerate(((-.51, -.15), (-.18, .18), (.15, .51)))]
    s.add('kscute', q[0], PLAIN, 'k4', insts=[(q[2], 'k4'), (kb(q[0], -1), '4'), (kb(q[2], -1), '4')], dens=1.0); s.add('kscuteT', q[1], TEAM(.34, .60, 1.4), 'k4', insts=[(kb(q[1], -1), '4')], dens=1.0, keep=True)
    N_ = [spine((2.62, y, .50), (2.70, y + .02, .50 + h), .040, (-.03, 0, 0)) for y, h in ((-.36, .26), (-.12, .20), (.13, .27), (.37, .21))]; s.add('kspine', N_[0], HORN, 'k4', insts=[(f, 'k4') for f in N_[1:]] + [(kb(f, -1), '4') for f in N_], dens=1.0, split=0)
    pb = sweep(Path([(2.68, 0, -.2), (2.69, 0, .5), (2.70, 0, 1.02)], (0, 1, 0)), [(0, 0), (.01, .15), (.2, .175), (.55, .135), (.86, .105), (.97, .10), (1, 0)], xs=lambda a, t: 1 + .05 * np.sin(5 * a)); s.add('post', pb, S.meat(k=1.6, tone=('#3f1c26', '#8a4c4a'), fold=34), 'p4', insts=[(kb(pb, -1), '4')], dens=.8, keep=True, umin=5, imp=.8)
    PB = body(lambda p, a: np.stack(np.broadcast_arrays(2.69 + (.19 - .055 * np.asarray(p, float)) * np.cos(a), (.19 - .055 * np.asarray(p, float)) * np.sin(a), 1.04 * np.asarray(p, float)), -1), (2.69, 0, .5)); c = [plate(PB, hi, lo, D(a - 62), D(a + 62), thick=.045, lift=.005, side=.012, curl=.045, keel=.01, wide=SHIELD, seed=int(a) + 1, wave=.01) for hi, lo, a in ((.98, .50, 0), (.98, .50, 120), (.98, .50, 240), (.60, .06, 60), (.60, .06, 180), (.60, .06, 300))]
    s.add('postT', c[0], TEAM(.30, .60, 1.2), 'p4', insts=[(f, 'p4') for f in c[1:3]] + [(kb(f, -1), '4') for f in c[:3]], dens=1.0, keep=True); s.add('postP', c[3], PLAIN, 'p4', insts=[(f, 'p4') for f in c[4:]] + [(kb(f, -1), '4') for f in c[3:]], dens=1.0)
    tp = spine((2.69, 0, .96), (2.74, 0, 1.46), .085, (-.04, 0, 0)); s.add('postH', tp, S.horn(k=1.4), 'p4', insts=[(kb(tp, -1), '4')], dens=1.0, split=0, keep=True)
    # ---- the buttress: a pair of legs braced under a steep step
    bl = lambda g: limb([V(0, .05, .10), V(g * .30, .0, .16), V(g * .56, -.05, .02)], .075, .055); bs = lambda g: limb([V(g * .55, -.05, .06), V(g * .60, -.14, -.26), V(g * .50, -.24, -.52)], .062, .040); bc = lambda g: spike(V(g * .51, -.24, -.48), V(g * .42, -.36, -.63), .042, bend=(0, 0, .02), sink=.02)
    s.add('bthigh', bl(1), S.shell(k=1.3), 'u', insts=[(bl(-1), 'u')], dens=.9, keep=True, umin=4); s.add('bshin', bs(1), S.shell(k=1.3, tone=S.K.BLACKENED), 'u', insts=[(bs(-1), 'u')], dens=.9, keep=True, umin=4); s.add('bclaw', bc(1), HORN, 'u', insts=[(bc(-1), 'u')], dens=.9, split=0); s.add('bcap', move(beam(-.075, .075, .05, .205, -.60, .60, sq=2.6, amp=.012, seed=3, freq=6), ('z', 90)), FLESH, 'u', dens=.8, keep=True, umin=5)
    return s
ALL = {'resin-ramp': ramp}
if __name__ == '__main__': go(ALL)
