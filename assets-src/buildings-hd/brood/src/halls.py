"""Pustule, Chrysalis Chamber, Moth Roost, Gorge, Queen's Chamber.   halls.py OUT [size] [name ...]"""
import sys
from brood_parts import *
TEAM = lambda a=.30, b=.74, k=2.4: S.shell(k=k, team=S.band(a, b, .03)); PLAIN = S.shell(k=2.4); DARK = S.shell(k=2.4, tone=('#2a1210', '#5e2c1a'))
idx = lambda s, n: s.parts[[p.name for p in s.parts].index(n)]

def sprout(s, B, ps, R, h=.8, n=16, cage_r=.075, late='23', front=.05):
    """Building stages every domed hall shares: a resin heap of eggs, then ribs in a cocoon, then the back still in it."""
    c = B.centre; g = np.random.default_rng(1)
    resin_heap(s, (c[0], c[1]), R * .68, h, '1', dens=.6); q = np.sqrt(np.linspace(.0, .55, n)) * R * .9
    eggs(s, [((c[0] + r * np.cos(a), c[1] + r * np.sin(a), h * (1 - (r / (R * .7)) ** 2) * .95 + .06), .075 * R, (np.cos(a) * r / R, np.sin(a) * r / R, .8)) for r, a in zip(q, np.arange(n) * 2.4)], '1', 'seedegg', dens=.8)
    horns(s, [(polar(R * .90, a, .1, 3.2), polar(R * .96, a + 3, .1 + g.uniform(.25, .5) * R ** .5, 3.2), .04 * R ** .5, (0, 0, 0)) for a in np.linspace(-80, 250, 11)], '1', 'peg', split=0)
    k = len(ps); lk = ['2' if i < k // 2 else late for i in range(k)]; cage(s, B, ps, r=cage_r, looks=lk); cocoon(s, B, ps, looks=lk[:-1])

def pustule():
    s = S.Structure('pustule'); pad(s, .94, .16, seed=5, dens=.7); B = dome(.86, 2.12, .84, y0=.06, z0=-.08, k=2.4, pc=.62, ex=.92)
    core(s, B, k=(.94, .95, .96), dens=.5); ps = [.03, .20, .42, .64, .955]; F = bands(B, ps, q=1.56, thick=.07, lift=.045, curl=.07, seed=2)
    s.add('shieldA', F[0], S.film_mat(cell=.32, light=.25), '34D', dens=.8, split=2); s.add('shieldB', F[1], TEAM(), '34', insts=[(F[3], '4D')], dens=.8, split=2); s.add('shieldC', F[2], PLAIN, '4', dens=.8, split=2)
    s.add('hurt', F[1], S.crack(TEAM(), 2, size=.4), 'D', insts=[(F[2], 'D', (None, jag(3, .5, .2)))], cut=(None, jag(5, .55, .2)), dens=.6)
    mouth(s, -.86, .24, .46, .02, depth=.42, teeth=0, lip=.09)
    ring_stack(s, [(0, .10, 1.75), (0, .12, 2.2), (0, .08, 2.55), (0, 0, 2.9)], .24, .17, 5, '4D', cutlook='4')
    # the sacs that give it its name, swollen out between the plates
    sac = []
    for i, (p, q, r) in enumerate(((.36, 1.15, .23), (.60, 1.0, .26), (.30, .72, .15), (.48, 1.38, .20), (.40, -1.2, .24), (.63, -.9, .22), (.52, -1.42, .19), (.80, .5, .20))): x = B(np.array(p), np.array(q)); sac.append(lumpy(ovoid(x + V(np.sign(q) * .05, 0, .0), r, r * 1.9, (np.sin(q), .1, np.cos(q) * .6), fat=.55), .02, 5, i, 2))
    SM = S.film_mat(tone=('#6a3a5c', '#c08aa0'), light=.35, cell=.16)
    s.add('sacA', sac[0], SM, '34D', insts=[(x, l) for x, l in zip(sac[2::2], ('34D', '4', '4D'))], split=0, imp=1.5); s.add('sacB', sac[1], SM, '34D', insts=[(x, '4D') for x in sac[3::2]], split=0, imp=1.5)
    s.add('footsac', lumpy(ovoid((-.55, -.88, .13), .15, .36, (.3, .2, 1)), .015, 6, 3), SM, '234D', insts=[(lumpy(ovoid(c, r, r * 2.3, a), .015, 6, i), '234D') for i, (c, r, a) in enumerate((((-.34, -.98, .09), .11, (-.2, -.5, 1)), ((.52, -.92, .10), .13, (.3, -.4, 1))))], split=0, imp=1.5)
    leg(s, [(x * 1.16, y, 90 - x * 90 + x * d) for x in (-1, 1) for y, d in ((-.5, -14), (.55, 14))], '34D', .72)
    roots(s, [(*polar(1.0, a, 0, 3)[:2], a + d) for a, d in ((-62, 10), (-20, -10), (25, 12), (65, -8), (110, 12), (155, -10), (200, 8), (-120, -10))], '1234D', r=.05, reach=.32)
    sprout(s, B, [.12, .32, .54, .76, .93], 1.0, .55, 12, .055); wreck(s, B, TEAM(), 3, n=6, height=.26, dens=.6); return s

def chrysalis():
    s = S.Structure('chrysalis-chamber'); pad(s, 1.38, .18, seed=6, dens=.6)
    dais = lathe([(0, .52), (.85, .52), (1.02, .56), (1.16, .52), (1.24, .36), (1.30, .12), (1.22, -.2), (0, -.2)], n=2.6, rm=lobes(3, .02)); s.add('dais', lumpy(dais, .02, 3, 2), S.meat(k=3, tone=('#4a1f2c', '#a86560'), fold=24), '234D', dens=.7, imp=.5)
    CB = body(lambda p, q: np.stack(np.broadcast_arrays((1.36 - .28 * np.asarray(p) ** 2) * squircle(q, 3) * np.cos(q), (1.36 - .28 * np.asarray(p) ** 2) * squircle(q, 3) * np.sin(q), -.02 + .68 * np.asarray(p)), -1), (0, 0, .2)); D = np.radians
    col = [plate(CB, 0, 1, D(a - 25), D(a + 25), thick=.07, lift=.03, side=.025, wide=SHIELD, wave=.012, seed=i, curl=.03) for i, a in enumerate(np.arange(-90, 270, 40))]
    s.add('collarA', col[1], TEAM(.50, .80), '34D', insts=[(c, '34D') for c in col[4::3]], dens=.9); s.add('collarB', col[2], PLAIN, '34D', insts=[(c, '34D') for c in col[5::3]], dens=.9); s.add('collarC', col[3], DARK, '34D', insts=[(c, '34D') for c in (col[0], col[6])], dens=.9)
    # the chrysalis: a great silk-bound pupa, its rings showing through, lit from inside down one split
    ax = Path([(0, 0, .42), (.02, -.02, 1.6), (0, .04, 2.8), (0, .08, 3.92)], (1, 0, 0)); v = np.linspace(0, 1, 40); rr = .82 * np.sin(np.pi * v ** .78) ** .72
    pupa = sweep(ax, [(t, max(0, r) * (1 - .055 * np.abs(np.sin(t * 9 * np.pi)) ** 6 * (t > .3))) for t, r in zip(v, rr)], xs=lambda a, t: 1 + .02 * np.sin(3 * a + 4 * t))
    def silk(c):
        L = 3.6; a = 2 * np.pi * c.u; w1 = np.abs(np.sin(a * 5 + c.v * 34 + 2.2 * noise(c.P, 2, 1, 3))); w2 = np.abs(np.sin(a * 4 - c.v * 41 + 2.4 * noise(c.P, 2, 2, 3))); th = np.maximum(1 - w1 / .16, 0) + np.maximum(1 - w2 / .13, 0); n = noise(c.P, 3, 3, 3); f = noise(c.P, 45, 1, 3)
        rg = np.abs(np.sin(c.v * 9 * np.pi)) ** .5; dk = smooth(.0, .8, noise(c.P, 1.3, 5, 3) + .1); col = mix(S.srgb('#8f6f4a'), S.srgb('#eadbb4'), clamp(.45 + .3 * rg + .25 * n + .1 * f)); col = mix(col, S.srgb('#6b4428'), dk * .5); col = mix(col, S.srgb('#f5ecd0'), clamp(th) * .55)
        sp = np.exp(-((np.minimum(np.abs(c.u - .75), 1) + .012 * noise(c.P, 4, 4, 3)) / .022) ** 2) * smooth(.22, .34, c.v) * (1 - smooth(.72, .84, c.v)); col = mix(col, S.srgb(S.LIME) * .8, sp); inn = smooth(.2, .8, noise(c.P, 1.8, 2, 2)) * (1 - dk) * .12
        return S.out(c, th * .006 + n * .012 + f * .0015 - sp * .03, col, .42 - .12 * rg + .1 * f - .25 * sp, emis=(sp * .9 + inn * (1 - clamp(th)))[..., None] * S.srgb('#b8e060'))
    s.add('pupa', pupa, silk, '34D', dens=1.0, split=3); s.add('bud', lumpy(ovoid((0, 0, 1.15), .62, 1.5, fat=.4), .03, 4, 3), silk, '2', dens=.6)
    A = np.radians([-60, 0, 60, 120, 180, 240]); C6 = []
    for i, a in enumerate(A):
        d = V(np.cos(a), np.sin(a), 0); C6.append([d * 1.14 + V(0, 0, .1), d * 1.18 + V(0, 0, 1.0), d * 1.06 + V(0, 0, 2.2), d * .72 + V(0, 0, 3.25), d * .22 + V(0, 0, 4.12)])
    seg = []                                                         # six jointed arms holding it, four collars each
    for i, P_ in enumerate(C6):
        p = Path(P_, up=np.cross(P_[0] * V(1, 1, 0), V(0, 0, 1)))
        for j in range(4): a0, a1 = j * .235, j * .235 + .27; r = .15 - .022 * j; seg.append((sleeve(p, [(0, r * .86), (.2, r), (.7, r * .92), (1, r * 1.16)], a0, a1, lip=.02, depth=.05), j, i))
    late = lambda j, i: ('34D' if j < 2 else '4D') if i not in (0,) else ('34D' if j < 2 else '4')
    for n, js, m in (('armA', (0, 2), PLAIN), ('armB', (1, 3), S.shell(k=1.8, team=lambda c: smooth(.3, .36, c.v) * (1 - smooth(.75, .8, c.v))))):
        G = [(f, late(j, i)) for f, j, i in seg if j in js]; s.add(n, G[0][0], m, G[0][1], insts=G[1:], dens=.9, keep=True, split=1 if n == 'armA' else 0, umin=4)
    horns(s, [(P_[3] * .62 + P_[4] * .38 + V(0, 0, .05), P_[4] * V(.5, .5, 1) + V(0, 0, .10), .085, tuple(P_[4] * V(.5, .5, 0) + V(0, 0, .1)), '4D' if i else '4') for i, P_ in enumerate(C6)], '4D', 'tip', split=0)
    horns(s, [(P_[k] * 1.03, P_[k] * V(1.32, 1.32, 1) + V(0, 0, .30), .06, (0, 0, -.1), '4D') for P_ in C6 for k in (1, 2)], '4D', 'thorn', split=0)
    mouth(s, -1.26, .30, .30, .20, depth=.32, teeth=0, lip=.07, looks='34D')
    eggs(s, clutch((.95, -.62, .56), .09, 5, 3) + clutch((-.98, .55, .56), .09, 5, 4), '34D', 'daisegg')
    leg(s, [(*polar(1.70, a, 0, 3.2)[:2], a) for a in (-45, 5, 45, 135, 175, 225)], '34D', .9)
    roots(s, [(*polar(1.45, a, 0, 3)[:2], a + d) for a, d in ((-68, 10), (-22, -12), (24, 12), (68, -8), (110, 12), (156, -10), (202, 8), (-112, -10))], '1234D', r=.07, reach=.34)
    Bk = dome(1.05, 2.5, 1.0, z0=0); g = np.random.default_rng(1); resin_heap(s, (0, 0), .95, .8, '1', dens=.6)
    eggs(s, [((r * np.cos(a), r * np.sin(a), .78 * (1 - r ** 2) + .06), .10, (np.cos(a) * r, np.sin(a) * r, .8)) for r, a in zip(np.sqrt(np.linspace(0, .6, 15)), np.arange(15) * 2.4)], '1', 'seedegg', dens=.8); horns(s, [(polar(1.2, a, .1), polar(1.28, a + 3, .1 + g.uniform(.3, .6)), .05, (0, 0, 0)) for a in np.linspace(-80, 250, 11)], '1', 'peg', split=0)
    rib = [tube([P_[0], P_[1], P_[2], P_[3]], .085, taper=.5) for P_ in C6]; s.add('cage', rib[0], S.horn(k=2, tip_at=2), '2', insts=[(r, '2') for r in rib[1:]], dens=.6, keep=True, split=0); EG = body(lambda p, q: (lambda r, z: np.stack(np.broadcast_arrays(r * np.cos(q), r * np.sin(q), z), -1))(1.02 * np.sin(np.pi * (.12 + .74 * np.asarray(p))) ** .6, .30 + 3.0 * np.asarray(p)), (0, 0, 1.6))
    co = [membrane(EG, .02, .97, a, a + D(60), thick=.035, seed=i) for i, a in enumerate(A)]; s.add('cocoon', co[1], S.film_mat(cell=.6), '2', insts=[(co[i], '2') for i in (2, 3, 4)], dens=.6, split=0); s.add('caul', lumpy(sweep(ax, [(t, max(0, r) * 1.06) for t, r in zip(v[16:], rr[16:] * np.r_[0, .7, np.ones(22)])]), .02, 3, 2), S.film_mat(cell=.4), '3', dens=.7)
    wreck(s, dome(1.1, 2.0, 1.1), silk, 4, n=6, height=.3, dens=.5); idx(s, 'armA').insts += [S.Inst(lay(seg[i][0], i, to), 'R', None) for i, to in ((0, (.9, -.8)), (8, (-1.0, .5)), (18, (.4, 1.0)))]; return s

def fan(c, a0, a1, R, drop=.2, up=.35, tip=.12):
    """A wing: a scalloped web of film from a root point, spread between two headings, sagging to its edge."""
    def B(p, q):
        p = np.asarray(p, float); q = np.asarray(q, float); a = a0 + (a1 - a0) * q; r = R * p * (1 - .16 * np.abs(np.sin(q * 4 * np.pi)) ** .8 * smooth(.5, 1, p) + .05); z = c[2] + up * np.sin(np.pi * .62 * p) - drop * p ** 3 + tip * np.sin(q * 4 * np.pi) ** 2 * p
        return np.stack(np.broadcast_arrays(c[0] + r * np.cos(a), c[1] + r * np.sin(a), z), -1)
    return body(B, (c[0], c[1], c[2] - 2))

def moth_roost():
    s = S.Structure('moth-roost'); pad(s, 1.42, .2, seed=7, dens=.6); B = dome(1.22, 1.95, 1.28, y0=.08, z0=-.08, k=2.8)
    core(s, B, dens=.4); ps = [.05, .24, .42, .60, .955]; F = bands(B, ps, q=1.56, thick=.08, lift=.05, curl=.09, seed=3)
    s.add('bandA', F[0], DARK, '34D', insts=[(F[2], '34D')], dens=.8, split=2); s.add('bandB', F[1], TEAM(), '34', insts=[(F[3], '4D')], dens=.8, split=2); s.add('hurt', F[1], S.crack(TEAM(), 2, size=.45), 'D', dens=.6, cut=(None, jag(2, .6, .2)))
    mouth(s, -1.24, .46, .72, .0, depth=.7, teeth=7, tooth=.17, lip=.10)
    # the mast and the canopy: six great moth wings spread for landing on, each with an eye in the side's colour
    m0, m1 = V(0, .10, 1.6), V(0, .05, 3.25); ring_stack(s, [m0, (0, .12, 2.2), (0, .10, 2.75), m1 + V(0, 0, .55)], .34, .23, 6, '34D')
    def wing(team, sd):
        base = S.film_mat(tone=('#3a1c34', '#8a5470'), light=.07, cell=.34)
        def m(c):
            r = base(c); p = c.v; q = c.get('across'); n = noise(c.P, 7, sd, 3); vein = np.maximum(np.abs(np.sin(q * 4 * np.pi)) * -1 + .10, 0) / .10; r['h'] = r['h'] + vein * .012; r['col'] = mix(r['col'], S.srgb('#5a3015'), vein * .8); dust = smooth(.0, .7, noise(c.P, 60, 2, 2) * .5 + n + .2); r['col'] = mix(r['col'], S.srgb('#a98b5c'), dust * .35)
            d = np.hypot((q - .5) * 1.15, (p - .66) * 1.1) + .008 * n; eye = 1 - smooth(.165, .18, d); pup = 1 - smooth(.055, .068, d); ring = np.exp(-((d - .185) / .012) ** 2); edge = smooth(.88, .90, p + .012 * n); r['team'] = clamp(eye * (1 - pup) + edge) * team; tt = r['team']
            r['col'] = mix(r['col'], np.ones(3) * .62 * (1 + .12 * n)[..., None], tt); r['col'] = mix(r['col'], S.srgb('#1a0b0c'), clamp(ring)); r['col'] = mix(r['col'], S.srgb('#efe0a0'), pup); r['rough'] = clamp(r['rough'] + .28); r['emis'] = r['emis'] * (1 - tt)[..., None] + (pup * .5)[..., None] * S.srgb('#d8e87a'); return r
        return m
    W = []
    for i, (a, R, z) in enumerate(((-90, 1.34, 3.02), (-32, 1.55, 3.10), (28, 1.5, 3.02), (90, 1.4, 3.12), (152, 1.5, 3.02), (212, 1.55, 3.10))): W.append(plate(fan((0, .06, z), np.radians(a - 33), np.radians(a + 33), R, seed_drop(i), .30), .06, 1.0, .0, 1.0, thick=.05, lift=0, keel=0, wave=.004, seed=i, edge=.02))
    s.add('wingA', W[0], wing(1, 1), '4D', insts=[(W[2], '4D'), (W[4], '4')], dens=.9, imp=3, split=1); s.add('wingB', W[1], wing(1, 2), '4', insts=[(W[3], '4D'), (W[5], '4D')], dens=.9, imp=3, split=1); s.add('wing_hurt', W[1], S.crack(wing(1, 2), 3, size=.4, seep=.2), 'D', insts=[(W[4], 'D', (None, jag(6, .6, .22)))], cut=(None, jag(3, .55, .22)), dens=.6, imp=2)
    sp = []
    for i, (a, R, z) in enumerate(((-90, 1.34, 3.02), (-32, 1.55, 3.10), (28, 1.5, 3.02), (90, 1.4, 3.12), (152, 1.5, 3.02), (212, 1.55, 3.10))):
        f = fan((0, .06, z), np.radians(a - 33), np.radians(a + 33), R, seed_drop(i), .30); q = .0; sp.append(tube([f(np.array(p), np.array(q)) - V(0, 0, .01) for p in (.08, .35, .65, 1.0)], .045, taper=.35))
    s.add('strut', sp[0], S.horn(k=1.4, tip_at=1.5), '34D', insts=[(x, '34D') for x in sp[1:]], dens=.9, keep=True, split=0, imp=1.4)
    # cocoons hanging under the wings
    hang = [(polar(.86, a, 2.55, 2), .13, 'x') for a in (-62, -5, 58, 120, 182, 242)]; H = [sweep(Path([c + V(0, 0, .55), c + V(0, 0, .28), c, c - V(.02, 0, .34)], (1, 0, 0)), [(0, 0), (.01, .018), (.42, .02), (.55, .10), (.75, r * 1.05), (.92, r * .7), (.985, r * .28), (1, 0)]) for c, r, _ in hang]
    s.add('hang', H[0], S.egg_mat(('#7d6038', '#d8c492'), glow=.12, k=1.5), '4D', insts=[(h, '4D' if i % 3 else '4') for i, h in enumerate(H[1:])], split=0, imp=1.4)
    spiracles(s, [(grown(B, (1.09, 1.05, 1.08))(np.array(p), np.array(q)), (np.sign(q), 0, .5), '34D') for p in (.33, .52, .72) for q in (-1.05, 1.05)], r=.085)
    leg(s, [(x * 1.72, y, 90 - x * 90 + x * d) for x in (-1, 1) for y, d in ((-.85, -14), (.1, 0), (1.0, 14))], '34D', 1.0)
    roots(s, [(*polar(1.50, a, 0, 3.4)[:2], a + d) for a, d in ((-62, 10), (-20, -10), (25, 12), (65, -8), (110, 12), (155, -10), (200, 8), (-120, -10))], '1234D', r=.065, reach=.32)
    sprout(s, B, [.08, .27, .46, .66, .93], 1.42, .75); wreck(s, B, TEAM(), 5, n=6, height=.33, dens=.5); idx(s, 'wing_hurt').insts += [S.Inst(lay(W[i], i + 3, to, tilt=t, flat=True), 'R', (None, jag(i, .75, .15))) for i, to, t in ((0, (.5, -.7), 16), (3, (-.75, .45), 24))]; return s
def seed_drop(i): return (.42, .30, .38, .28, .40, .33)[i]

def gorge():
    s = S.Structure('gorge', 'building'); pad(s, 1.92, .22, seed=8, dens=.5); B = dome(1.72, 2.62, 1.75, y0=.14, z0=-.1, k=3.0)
    core(s, B, dens=.4); ps = [.06, .22, .40, .58, .76, .955]; F = bands(B, ps, q=[1.45, 1.56, 1.58, 1.56, 1.5], thick=.10, lift=.06, curl=.11, seed=4)
    s.add('bandA', F[1], TEAM(k=2.6), '34', insts=[(F[3], '4D')], dens=.6, split=3); s.add('bandB', F[2], PLAIN, '34D', insts=[(F[4], '4')], dens=.6, split=3); s.add('brow', F[0], DARK, '34D', dens=.7, split=2)
    s.add('hurt', F[1], S.crack(TEAM(k=2.6), 4, size=.55), 'D', insts=[(F[4], 'D', (None, jag(4, .5, .2)))], cut=(None, jag(3, .6, .2)), dens=.45)
    mouth(s, -1.80, .98, 1.18, .12, depth=1.2, teeth=13, tooth=.52, lip=.20, tilt=.05, dens=.8)
    horns(s, [(V(x, -1.92, .04), V(x * .92, -1.98, .44 + .1 * (i % 2)), .075, (0, -.15, 0)) for i, x in enumerate((-.75, -.5, -.25, .25, .5, .75))], '34D', 'lowtooth', split=0)
    TG = body(lambda p, q: np.stack(np.broadcast_arrays(np.asarray(q) * (1 + .25 * np.sin(np.pi * np.asarray(p))), -1.25 - 1.0 * np.asarray(p), .30 + .08 * np.sin(3 * np.asarray(p)) - .20 * np.asarray(p) ** 2 + .22 * (np.asarray(q) / .4) ** 2), -1), (0, -1.6, -1)); s.add('tongue', plate(TG, 0, 1, -.36, .36, thick=.16, lift=.0, keel=-.05, edge=.14, wave=.02), S.meat(k=2.6, tone=('#6a2434', '#d08a80'), fold=48, amp=.006), '34D', dens=.8)
    M = [Path([(x * 1.42, -1.55, .30), (x * 1.72, -2.05, .42), (x * 1.42, -2.42, .50), (x * .72, -2.36, .55)]) for x in (-1, 1)]; Mf = [sweep(p, [(0, 0), (.004, .16), (.12, .24), (.3, .22), (.6, .15), (.9, .05), (1, 0)], ry=.85) for p in M]
    s.add('mandible', Mf[0], S.horn(k=3), '34D', insts=[(Mf[1], '34D')], dens=.8, keep=True, split=2, imp=2); horns(s, [(V(x * 1.38, -2.36, .5), V(x * 1.02, -2.10, .52), .06, (0, 0, .05)) for x in (-1, 1)], '34D', 'mandtooth', split=0)
    # the stomach swelling out of its back in a collar of plates, and one stack
    s.add('sac', lumpy(ovoid((-.25, .45, 2.78), .78, 1.35, (-.1, 0, 1), fat=.5), .05, 1.6, 3, 3), S.film_mat(tone=('#5a2c50', '#b88098'), light=.20, cell=.42), '4D', dens=.7, imp=1.2, split=1); s.add('sacring', lathe([(0, 2.30), (.75, 2.32), (.90, 2.42), (.99, 2.38), (1.0, 2.2), (.9, 2.0), (0, 2.0)], c=(-.25, .45), n=2.1, rm=lobes(3, .03)), PLAIN, '4D', dens=.7, split=1)
    ring_stack(s, [(.86, .95, 2.0), (.98, 1.05, 2.5), (1.04, 1.05, 2.95), (1.06, 1.0, 3.38)], .25, .18, 5, '4D', cutlook='4')
    horns(s, [(B(np.array(p), np.array(q)), B(np.array(p), np.array(q)) + V(np.sin(q) * .5, .1, np.cos(q) * .62), .09, (0, -.1, .08), '34D' if p < .5 else '4D') for p, q in ((.28, .22), (.28, -.22), (.46, .75), (.46, -.75), (.64, 1.0), (.64, -1.0), (.80, .7), (.80, -.7))], '34D', 'thorn', split=0)
    spiracles(s, [(grown(B, (1.08, 1.04, 1.07))(np.array(p), np.array(q)), (np.sign(q), 0, .5), '34D') for p in (.31, .50, .69) for q in (-1.12, 1.12)], r=.10)
    leg(s, [(x * 2.2, y, 90 - x * 90 + x * d) for x in (-1, 1) for y, d in ((-.9, -14), (.2, 0), (1.25, 14))], '34D', 1.3)
    roots(s, [(*polar(1.98, a, 0, 3.4)[:2], a + d) for a, d in ((-55, 10), (-20, -10), (25, 12), (65, -8), (110, 12), (155, -10), (200, 8), (-125, -10))], '1234D', r=.08, reach=.34)
    sprout(s, B, [.10, .25, .42, .60, .77, .93], 1.92, .95, 18, .09); wreck(s, B, TEAM(k=2.6), 6, n=8, height=.33, dens=.4); return s

def queens():
    s = S.Structure('queens-chamber'); pad(s, 1.42, .2, seed=9, dens=.6); B = dome(1.12, 2.35, .92, y0=-.32, z0=-.08, k=2.7)
    core(s, B, dens=.45); ps = [.05, .26, .50, .74, .955]; F = bands(B, ps, q=1.56, thick=.08, lift=.05, curl=.09, seed=6)
    s.add('bandA', F[0], TEAM(.45, .80), '34', insts=[(F[2], '4')], dens=.8, split=2); s.add('bandB', F[1], PLAIN, '34D', insts=[(F[3], '4D')], dens=.8, split=2); s.add('hurt', F[0], S.crack(TEAM(.45, .80), 2, size=.45), 'D', insts=[(F[2], 'D')], cut=(None, jag(2, .68, .2)), dens=.6)
    mouth(s, -1.26, .42, .82, .0, depth=.65, teeth=9, tooth=.18, lip=.12)
    # the brood-sac behind: a long ringed belly full of eggs
    bp = Path([(0, .30, .75), (0, .75, .98), (0, 1.15, .88), (0, 1.50, .55)], (0, 0, 1)); t = np.linspace(0, 1, 40); belly = sweep(bp, [(x, .70 * np.sin(np.pi * (.12 + .88 * x)) ** .55 * (1 - .07 * np.abs(np.cos(x * 6 * np.pi)) ** 8) if 0 < x < 1 else 0) for x in t], rx=1.15)
    def bm(c):
        r = S.egg_mat(('#a8764e', '#ecd6a8'), glow=.16, k=2.4)(c); rg = np.abs(np.cos(c.v * 6 * np.pi)) ** 8; d, i = cells_(c.P); sh = 1 - smooth(.02, .085, d); r['col'] = mix(r['col'], S.srgb('#f5ecc0'), sh * .4); r['h'] = r['h'] + sh * .008; r['col'] = mix(r['col'], S.srgb('#5e2418'), rg * .75); r['emis'] = r['emis'] + (sh * .12 * (1 - rg))[..., None] * S.srgb('#d8e87a'); return r
    s.add('belly', belly, bm, '4D', dens=.9, imp=1.2, split=2); s.add('bellybud', lumpy(ovoid((0, .85, .7), .55, 1.1, (0, 1, .1)), .03, 3, 2), S.film_mat(cell=.4), '23', dens=.7)
    rb = [tube([V(x * .30, y, .10), V(x * 1.02 * w, y + .02, .62), V(x * .85 * w, y + .03, 1.30 * h), V(0, y + .04, 1.66 * h)], .06, taper=.8) for x in (-1, 1) for y, w, h in ((.62, 1, 1.05), (1.02, .95, .98), (1.36, .8, .72))]; s.add('bellyrib', rb[0], S.horn(k=1.8, tip_at=2), '4D', insts=[(x, '4D') for x in rb[1:]], dens=.8, keep=True, split=0)
    # the crown: five tall spines; two great ear fins in the side's colour
    cr = [(V(x, y, z), V(x * 1.5, y - .05, h), .11, (x * .15, .08, 0), l) for x, y, z, h, l in ((0, -.18, 2.0, 4.38, '4D'), (-.34, -.25, 1.95, 3.85, '4'), (.34, -.25, 1.95, 3.9, '4D'), (-.62, -.30, 1.8, 3.3, '4D'), (.62, -.30, 1.8, 3.35, '4D'), (0, -1.0, 1.55, 2.65, '34D'))]; cr.append((*cr[1][:4], 'D', (None, jag(4, .4, .05)))); horns(s, cr, '4D', 'crown', split=2)
    FN = lambda x: body(lambda p, q: V(x * .92, -.50, 1.1) + np.stack(np.broadcast_arrays(x * (.30 * np.asarray(p) + .12 * np.asarray(q) ** 2 + .25 * np.asarray(p) ** 2), .50 * np.asarray(q) * np.sin(np.pi * np.clip(.16 + .80 * np.asarray(p), 0, 1)) ** .8 + .30 * np.asarray(p), 2.1 * np.asarray(p)), -1), (0, -.4, 1.5))
    def fin(c):
        r = S.film_mat(tone=('#4a2338', '#8a5060'), light=.05, cell=.3)(c); q = c.get('across'); n = noise(c.P, 6, 2, 3); v = np.maximum(.09 - np.abs(np.sin((q - .5) * 5 * np.pi)), 0) / .09; e = smooth(.03, .08, c.get('edge')); r['col'] = mix(r['col'], np.ones(3) * .6 * (1 + .15 * n)[..., None], e * (1 - v)); r['team'] = e * (1 - v) * smooth(-.75, -.45, noise(c.P, 9, 4, 3)); r['h'] = r['h'] + v * .012; r['rough'] = r['rough'] + .1; r['emis'] = r['emis'] * 0; return r
    fs = [plate(FN(x), 0, 1, -1, 1, thick=.055, lift=0, keel=.0, wave=.008, edge=.04) for x in (-1, 1)]; s.add('fin', fs[0], fin, '34', insts=[(fs[1], '4D')], dens=.9, imp=3, split=1); s.add('fin_hurt', fs[0], S.crack(fin, 3, size=.4, seep=.2), 'D', cut=(None, jag(3, .55, .2)), dens=.6)
    horns(s, [(V(x * .55, -1.22, .10), V(x * .34, -1.62, .55), .10, (x * .4, -.25, 0)) for x in (-1, 1)], '34D', 'tusk', split=1)
    eggs(s, clutch((-1.08, -1.05, .20), .09, 6, 3) + clutch((1.12, -1.0, .20), .09, 5, 4), '34D', 'dooregg')
    spiracles(s, [(grown(B, (1.09, 1.05, 1.08))(np.array(p), np.array(q)), (np.sign(q), 0, .5), '34D') for p in (.40, .62) for q in (-1.12, 1.12)], r=.08)
    leg(s, [(x * 1.70, y, 90 - x * 90 + x * d) for x in (-1, 1) for y, d in ((-.75, -14), (.2, 0), (1.05, 14))], '34D', 1.0)
    roots(s, [(*polar(1.50, a, 0, 3.4)[:2], a + d) for a, d in ((-62, 10), (-20, -10), (25, 12), (65, -8), (110, 12), (155, -10), (200, 8), (-120, -10))], '1234D', r=.065, reach=.32)
    sprout(s, B, [.09, .30, .52, .74, .93], 1.40, .75); wreck(s, dome(1.2, 2.0, 1.25), TEAM(), 7, n=7, height=.33, dens=.5); q = idx(s, 'crown'); q.insts += [S.Inst(lay(q.fn, 4, (.7, -.8), 84), 'R', (None, jag(1, .7, .04))), S.Inst(lay(q.fn, 9, (-.8, .5), 88), 'R', (jag(3, .25, .04), None))]; return s
def cells_(P): d, i = S.cells(P, .17, 12); return d[..., 0], i

ALL = {'pustule': pustule, 'chrysalis-chamber': chrysalis, 'moth-roost': moth_roost, 'gorge': gorge, 'queens-chamber': queens}
def build(n): return ALL[n]()
if __name__ == '__main__':
    for k in sys.argv[3:] or ALL: build(k).build(sys.argv[1], size=int(sys.argv[2]) if len(sys.argv) > 2 else 2048)
