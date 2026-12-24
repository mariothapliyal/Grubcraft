"""Climbing Hulk: the Brood's living siege tower. A huge pillar-legged beetle carries a deck of cast resin planks inside a
parapet of chitin posts and team cloth; two hooked forelegs grip the wall while a plank ramp with folding wings swings
down onto it.    python hulk.py OUT_DIR [-v] [--no-tex]"""
from giants import *
K = 2.4; D = lambda *a: V(*a)
ZD, HZ, HY, RW = 4.30, 4.35, -1.45, 1.80; DY0, DY1, DX = -1.35, 1.65, 1.72; Z1, Z2, Z3 = HZ, HZ + 1.7, HZ + 2.85
SHELL = lambda **k: sc(chitin(rim=.026, pit=.017, pit_h=.0012, **k), K)
DARK = sc(chitin(tone=BLACKENED, rim=.026, pit=.016, mud=.5), K); AMBER_ = sc(KNEE, K); HORN = sc(horn_mat(rings=9), K); RESIN = sc(resin(), 1.6)
BODYW = along_y(['Body', 'Abd'], [1.0], .35)
# ---- boards: a flat rounded beam from a to b; across = its width direction
C8 = np.array([.105, .145, .355, .395, .605, .645, .855, .895])
def board(a, b, w, t, across, sag=0.0, taper=0.0, warp=0.0, seed=0):
    a, b = np.array(a, float), np.array(b, float); d = unit(b - a); ac = unit(np.array(across, float)); up = np.cross(ac, d); L = np.linalg.norm(b - a); mid = (a + b) / 2 + up * sag
    p = Path([a, mid, b], up=up) if sag else Path([a, b], up=up); ph = seed * 1.7
    def xs(an, s): return (np.abs(np.cos(an)) ** 7 + np.abs(np.sin(an)) ** 7) ** (-1 / 7) * (1 + warp * np.sin(s * 9 + ph + 2 * np.cos(an)))
    f = sweep(p, [(0, 0), (0, .90), (.012, 1), (.988, 1), (1, .90), (1, 0)], rx=lambda s: w / 2 * (1 - taper * np.asarray(s)), ry=t / 2, xs=xs)
    def feat(u, v):
        s = f.t_of(v); an = 2 * np.pi * u; m = (np.abs(np.cos(an)) ** 7 + np.abs(np.sin(an)) ** 7) ** (-1 / 7); e = np.minimum(np.minimum(s, 1 - s) * L, (1 - np.abs(np.cos(an) * m)) * w / 2 + (np.abs(np.sin(an) * m) < .8) * 0.0)
        return dict(edge=np.maximum(e, 0), t=s, len=L, wear=smooth(.3, .9, np.sin(an) * m) * smooth(.5, .1, np.abs(np.cos(an) * m)) * .9, growth=np.sin(s * L * 30) * .4)
    f.feat = feat; f.L = L; return f
def board_lods(f, n=4, l2=True, l3=True):
    kv = f.kv; x = np.linspace(kv[2], kv[3], n); u8 = np.r_[C8, 1 + C8[0]]; u4 = np.array([.125, .375, .625, .875, 1.125])
    return ((u8, np.r_[0, kv[1], x, kv[4], 1]), (u4, [0, kv[1], kv[4], 1]), (u4, [0, kv[1], kv[4], 1]) if l2 else None, (u4, [0, kv[1], kv[4], 1]) if l3 else None)
def boards(G, name, items, mat, two=False, lods=None, n=4, l2=True, l3=True, dens=1.0):
    f = items[0][0]; (G.add2 if two else G.add)(name, f, lods or board_lods(f, n, l2, l3), mat, items[0][1], inst=items, feat=f.feat, dens=dens)
def far_box(G, name, c, s, mat, bone, dens=.25, lods=(2, 3)):
    """A plain box that stands in for a row of boards at the far levels."""
    c, s = np.array(c, float), np.array(s, float); i = int(np.argmax(s)); d = np.eye(3)[i]; o = [k for k in range(3) if k != i]; j, k = (o[0], o[1]) if s[o[0]] >= s[o[1]] else (o[1], o[0])
    f = board(c - d * s[i] / 2, c + d * s[i] / 2, s[j] * 1.10, s[k] * 1.10, np.eye(3)[j]); u4 = np.array([.125, .375, .625, .875, 1.125]); kv = f.kv
    G.add(name, f, tuple((u4, [0, kv[1], kv[4], 1]) if l in lods else None for l in range(4)), mat, bone, feat=f.feat, dens=dens)
def drape(p0, p1, h, out, seed=0, ties=5, tail=0.0, belly=.05):
    """Cloth hung between p0 and p1 (its top edge), h long: it sags between its ties and folds below them. tail: swallow tail."""
    p0, p1, out = np.array(p0, float), np.array(p1, float), np.array(out, float); W = np.linalg.norm(p1 - p0)
    def P(v, t):
        x = t * ties; s = np.abs(np.sin(np.pi * x)); dr = v * h * (1 + .05 * np.sin(7 * t + seed)) - tail * h * smooth(.55, 1, v) * (1 - np.abs(2 * t - 1)) * 1.0
        q = p0 + (p1 - p0) * t[..., None]; z = -(dr + .055 * W / ties * 2 * s * (1 - v)); o = belly * np.sin(np.pi * v) + (.012 + .040 * v) * np.sin(2 * np.pi * x * 1.0 + seed + .8 * np.sin(3 * v + seed)) + .015 * np.sin(5.3 * np.pi * x + 2 * v)
        return q + out * o[..., None] + V(0, 0, 1) * z[..., None]
    def mk(th):
        def Q(v, t): n = plate_normal(P, v, t); return P(v, t), n * np.sign((n * out).sum(-1, keepdims=True) + 1e-9)
        return slab(Q, th, share=.5, edge=.03, edge_s=.03)
    f = mk(.042)
    def feat(u, v): t = np.where(u <= .5, u * 2, 2 - 2 * u); return dict(t=t, edge=np.minimum(np.minimum(t, 1 - t) * W, np.minimum(v + .1, 1 - v) * h), v=v, inner=(u > .5) * 1.0)
    f.feat = feat; f.mk = mk; return f
CLOTH = lambda lo=.0: sc(cloth(team=lambda c: smooth(.02, .05, c.get('edge') + .01 * noise(c.P, 12, 1, 2)), tone=('#6a573e', '#a18a62')), 1.6)
def hang(G, name, items, two=False, a=13, b=9, dens=.9):
    f = items[0][0]; mk = [i[0].mk for i in items]; L = sheet_lods(f.mk, a, b)
    (G.add2 if two else G.add)(name, f, ((sheet_us(a), slab_vs(b, .03)), (sheet_us(7), [0, .05, .35, .7, .95, 1], f.mk(.05)), (sheet_us(3), [0, .5, 1], f.mk(.09)), (sheet_us(1), [0, 1], f.mk(.10))), CLOTH(), items[0][1], inst=items if len(items) > 1 else None, feat=f.feat, dens=dens)

def body(G):
    # ---- the beast: a soft trunk, dark belly plates, a great shield, two wing-cases, a banded tail
    ax = Path([D(0, 1.75, 2.62), D(0, 1.0, 2.72), D(0, 0, 2.78), D(0, -.80, 2.78), D(0, -1.62, 2.72)])
    R = curve((0, .60), (.20, .98), (.45, 1.22), (.72, 1.27), (.90, 1.0), (1, .62)); RY = .92
    f = sweep(ax, [(0, 0), (0, .55), (.2, .93), (.45, 1.16), (.72, 1.20), (.90, .93), (1, .50), (1, 0)], ry=RY); G.add('Trunk', f, ((24, 12), (15, 7), (9, 5), (6, 3)), sc(flesh(fold=7, amp=.007), K), BODYW, feat=lambda u, v: dict(len=3.4), dens=.45)
    RT = lambda t: (R(t), R(t) * RY); ed = np.linspace(.10, .93, 6)
    for i in range(5):         # belly plates
        p = backplate(ax, RT, ed[i + 1] + .03, ed[i], 196, 344, lift=.0, rise=.045, thick=.05, bow=.10, hump=.014); G.add(f'Sternite{i}', p, plate_lods(p, 12, 6, l3=False), DARK, BODYW, feat=p.feat, dens=.6)
    for i, (a, b, l) in enumerate(((.62, .10, .03),)):      # wing-cases, split down the back
        def lace(c, m=SHELL(team=lambda c: (smooth(.16, .19, c.get('v')) * smooth(.36, .33, c.get('v')) + smooth(.66, .69, c.get('v')) * smooth(.86, .83, c.get('v'))) * (1 - c.get('inner')))): return m(c)
        p = backplate(ax, lambda t: (R(t) * 1.10, R(t) * 1.02), a, b, -4, 89, lift=l, rise=.03, thick=.06, bow=.10, flare=.05, hump=.05, lobes=.014); G.add2('Wingcase', p, plate_lods(p, 17, 12), lace, BODYW, feat=p.feat, dens=1.0)
    for i, (a, b, l) in enumerate(((.80, .56, .05), (1.0, .70, .085))):      # the neck shield in two lapping halves, front one amber
        p = backplate(ax, lambda t: (R(t) * 1.06, R(t) * 1.0), a, b, -20, 200, lift=l, rise=.07, thick=.06, bow=.10, flare=.06, keel=.035, hump=.03, lobes=.018); G.add(f'Shield{i}', p, plate_lods(p, 23, 9), SHELL() if i == 0 else AMBER_, 'Body', feat=p.feat)
    tl = Path([D(0, 1.10, 2.72), D(0, 1.55, 2.66), D(0, 2.10, 2.50)]); g = ringed(tl, curve((0, .92), (.35, .90), (.75, .66), (1, .26)), 4, g=.10, soft=True, ry=.92); tb = lambda c: ((c.get('i') == 2)) * smooth(.12, .18, c.get('k')) * smooth(.88, .82, c.get('k'))
    G.add('Tail', g, ((26, g.k0), (16, g.k1), (10, g.k2), (6, g.k3)), sc(larval(team=tb), K), 'Abd', feat=g.feat, dens=.8)
    # ---- head
    hp = Path([D(0, -1.42, 2.72), D(0, -1.68, 2.74), D(0, -1.98, 2.66), D(0, -2.26, 2.50)]); hr = [(0, 0), (0, .50), (.08, .60), (.30, .665), (.50, .63), (.68, .53), (.72, .54), (.77, .47), (.90, .32), (.97, .17), (1, 0)]
    skull(G, hp, hr, K, chitin(tone=BLACKENED, rim=.03, pit=.014), lambda a, t: 1 - .10 * np.exp(-((np.sin(a) - .8) / .3) ** 2) * smooth(.6, 1, t) + .07 * np.exp(-((np.abs(np.cos(a)) - .85) / .16) ** 2 - ((t - .45) / .2) ** 2) * (np.sin(a) > 0), ry=.82, nu=24, brow=.72)
    p = backplate(hp, lambda t: (curve(*hr[1:])(t), curve(*hr[1:])(t) * .82), .78, .10, 35, 145, lift=.02, rise=.09, thick=.05, bow=.30, keel=.03, hump=.04); G.add('Headplate', p, plate_lods(p, 15, 7), AMBER_, 'Head', feat=p.feat)
    h = spike(D(0, -1.86, 3.12), D(0, -2.36, 3.86), .185, bend=(0, -.26, 0), sink=.16, flare=.05, tip_r=.010, n=11, xs=lambda a, t: 1 + .05 * np.abs(np.sin(t * 17)) * (1 - t)); spikes(G, 'Horn', [(h, 'Head')], HORN, nu=13, nv=11, l3=True)
    eyes(G, D(.565, -1.90, 2.80), V(.085, .150, .115), -20, K)
    jaws(G, D(.30, -2.05, 2.42), D(.05, -2.52, 2.26), .150, (.42, 0, .06), k=K, nv=12, nu=11)
    palps(G, [D(.14, -2.16, 2.34), D(.24, -2.36, 2.20), D(.22, -2.46, 2.04), D(.14, -2.46, 1.92)], .046, k=K)
    G.add('Mouth', blob(D(0, -2.14, 2.42), V(.22, .13, .13)), ((12, 7), (8, 4), None, None), sc(flesh(), K), 'Head', feat=lambda u, v: dict(len=.3), dens=.6)
    antennae(G, D(.42, -1.88, 3.08), D(.58, -2.10, 3.35), D(.86, -2.40, 3.44), .046, k=K, beads=8, club=1.5, thin=.6)
def limbs(G, fore=True):
    # ---- four pillar legs, and the two raised climbing legs with their hooks
    for n, p in {'L2': ((.92, -.30, 2.40), (1.22, -.32, 2.45), (1.60, -.36, 3.00), (1.66, -.36, 1.02), (1.64, -.40, 0)), 'L3': ((.86, .90, 2.34), (1.15, .90, 2.40), (1.58, .95, 2.90), (1.62, .96, 1.02), (1.60, 1.0, 0))}.items():
        leg(G, n, [D(*q) for q in p], 3.7, thorns=5, beads=5, clawl=.80, claws=4); kneeball(G, n, D(*p[2]), 3.7)
    if not fore: return
    p = ((.98, -1.02, 2.95), (1.28, -1.12, 3.10), (1.68, -1.75, 4.45), (1.60, -2.05, 3.75), (1.55, -2.12, 3.05)); leg(G, 'L1', [D(*q) for q in p], 2.35, thorns=4, beads=4, claws=0)
    F = D(*p[4]); hk = [(spike(F + D(x, .03, .16), F + D(x * 1.5 - .04, -.36, -.16), .072, bend=(0, -.10, .30), sink=.06, flare=.02, tip_r=.006, n=8), 'L1.tarsus') for x in (-.13, .0, .13)] + [(spike(F + D(0, .05, .12), F + D(0, .30, -.10), .060, bend=(0, .1, .25), sink=.05, tip_r=.006, n=8), 'L1.tarsus')]
    spikes(G, 'Hooks', hk, HORN, two=True, nu=7, nv=5, l3=False); G.add2('Fist', blob(F + D(0, 0, .16), V(.20, .16, .15)), ((11, 7), (8, 5), (5, 3), None), sc(SEG, 2.35), 'L1.tarsus', feat=lambda u, v: dict(edge=.1), dens=.7)

def deck(G, parapet=True):
    r = np.random.default_rng(3); n = 12; pw = 2 * DX / n
    boards(G, 'Plank', [(board(D(-DX + pw * (i + .5), DY0 - r.uniform(0, .05), ZD - .08 + r.uniform(-.012, .012)), D(-DX + pw * (i + .5) + r.uniform(-.01, .01), DY1 + r.uniform(0, .05), ZD - .08 + r.uniform(-.012, .012)), pw - .022, .15, V(1, 0, 0), warp=.012, seed=i), 'Deck') for i in range(n)], RESIN, n=5, l2=False, l3=False, dens=1.0)
    far_box(G, 'DeckFar', D(0, .15, ZD - .08), (2 * DX, 3.06, .15), RESIN, 'Deck')
    sl = [(sweep(Path([D(-DX - .10, y, ZD - .02), D(-.9, y + .02, ZD + .015), D(0, y, ZD + .03), D(.9, y - .02, ZD + .015), D(DX + .10, y, ZD - .02)]), [(0, 0), (0, .060), (.04, .085), (.10, .062), (.5, .058), (.90, .062), (.96, .085), (1, .060), (1, 0)], ry=.85), 'Deck') for y in (-1.15, -.2, .75, 1.52)]
    G.add('Sleeper', None, ((8, sl[0][0].kv), (6, sl[0][0].kv[[0, 1, 2, 4, 6, 7, 8]]), (4, sl[0][0].kv[[0, 1, 7, 8]]), None), SHELL(), None, inst=sl, feat=lambda u, v: dict(edge=.06, growth=np.sin(v * 60)), dens=.8)
    # under the deck: a hung membrane and ribs that grew down into the wing-cases
    def bag(u, v):
        a = 2 * np.pi * u; th = np.pi * v; m = (np.abs(np.cos(a)) ** 5 + np.abs(np.sin(a)) ** 5) ** (-1 / 5); s = np.minimum(1, 1.35 * np.sin(th) ** .7); return np.stack([1.66 * s * m * np.cos(a), .15 + 1.44 * s * m * np.sin(a), ZD - .28 + .17 * np.cos(th) * (1 + .10 * np.sin(5 * a)) - .05 * (v > .5) * np.sin(th) * np.sin(9 * a)], -1)
    G.add('Underbag', bag, ((28, 8), (16, 5), (8, 4), (4, 3)), sc(membrane(cell=.075), K), 'Deck', feat=lambda u, v: dict(edge=.3), dens=.5)
    ub = [(sweep(Path([D(1.66, y, ZD - .16), D(1.84, y + .02, 3.98), D(1.72, y + .03, 3.58), D(1.36, y + .02, 3.28)]), [(0, 0), (0, .10), (.08, .125), (.18, .10), (.45, .115), (.8, .13), (1, .16), (1, 0)], xs=ridged(3, .10)), 'Deck') for y in (-.95, -.12, .70, 1.38)]
    G.add2('Underrib', None, ((7, np.unique(np.r_[ub[0][0].kv, .6])), (5, ub[0][0].kv), (4, ub[0][0].kv[[0, 1, 4, 6, 7]]), None), SHELL(), None, inst=ub, feat=lambda u, v: dict(edge=.08, growth=np.sin(v * 50)), dens=.8)
    rp = [D(-DX - .02, DY0 - .02, ZD - .02), D(-DX - .02, .1, ZD + .02), D(-DX - .02, DY1 - .08, ZD - .01), D(-DX + .08, DY1 + .02, ZD), D(0, DY1 + .03, ZD + .02), D(DX - .08, DY1 + .02, ZD), D(DX + .02, DY1 - .08, ZD - .01), D(DX + .02, .1, ZD + .02), D(DX + .02, DY0 - .02, ZD - .02)]
    rm = sweep(Path(rp, straight=True), [(0, 0), (0, .10), (.01, .115), (.5, .105), (.99, .115), (1, .10), (1, 0)], xs=lambda a, t: 1 + .05 * np.sin(60 * t) + .03 * np.sin(131 * t + a)); q = np.unique(np.r_[0, rm.kv[[1, 2, -3, -2]], np.linspace(.03, .97, 19), .345, .372, .628, .655, 1])
    G.add('Rim', rm, ((9, q), (6, np.unique(np.r_[0, rm.kv[[1, -2]], .17, .345, .375, .5, .625, .655, .83, 1])), (4, [0, rm.kv[1], .36, .64, rm.kv[-2], 1]), (3, [0, rm.kv[1], .36, .64, rm.kv[-2], 1])), AMBER_, 'Deck', feat=lambda u, v: dict(edge=.08, growth=np.sin(v * 160)), dens=.8)
    hb = sweep(Path([D(-RW - .02, HY, HZ - .04), D(0, HY, HZ - .02), D(RW + .02, HY, HZ - .04)]), [(0, 0), (0, .17), (.02, .24), (.07, .25), (.11, .17), (.3, .155), (.36, .195), (.41, .155), (.59, .155), (.64, .195), (.70, .155), (.89, .17), (.93, .25), (.98, .24), (1, .17), (1, 0)], xs=ridged(6, .06))
    G.add('Hinge', hb, ((13, hb.kv), (9, hb.kv), (6, hb.kv[[0, 1, 3, 4, 11, 12, 14, 15]]), (4, hb.kv[[0, 1, 14, 15]])), SHELL(), 'Deck', feat=lambda u, v: dict(edge=np.abs(np.sin(v * 25)) * .06, growth=np.sin(v * 90)), dens=.9)
    vn = []
    for k in range(5): x = -1.4 + .7 * k; vn.append((sweep(Path([D(x + .14 * np.sin(i * 1.1 + k), DY0 + .2 + 2.7 * i / 9, ZD + .012 + .012 * np.sin(i * 2 + k)) for i in range(10)]), [(0, 0), (0, .022), (.5, .030), (1, .014), (1, 0)]), 'Deck'))
    G.add('Vein', None, ((5, np.r_[0, .01, np.linspace(.08, .92, 10), .99, 1]), (3, 7), None, None), sc(sac_mat(glow=.7), K), None, inst=vn, dens=.6)
    if not parapet: return
    HP = 1.22; po = []; f0 = None
    def post(b, ln, s=1.0): b = np.array(b, float); return (sweep(Path([b - V(0, 0, .12), b + V(ln[0] * -.35, ln[1] * -.35, HP * .5), b + V(ln[0], ln[1], HP * s)]), [(0, 0), (0, .115), (.10, .125), (.16, .095), (.45, .078), (.52, .092), (.58, .076), (.88, .070), (.93, .088), (.97, .070), (1, 0)], xs=ridged(3, .10)), 'Deck')
    sd = [post((DX - .02, y, ZD), (-.09, 0), s) for y, s in zip(np.linspace(DY0 + .30, DY1 - .12, 7), (1.10, .98, 1.02, .97, 1.03, .98, 1.10))]; kv = sd[0][0].kv
    pl = ((6, kv), (4, kv[[0, 1, 3, 5, 7, 8, 10]]), (4, kv[[0, 1, 9, 10]]), None); ft = lambda u, v: dict(edge=.05, growth=np.sin(v * 45))
    G.add2('Post', None, pl, SHELL(), None, inst=sd, feat=ft, dens=.9); G.add('PostBack', None, pl, SHELL(), None, inst=[post((x, DY1 - .02, ZD), (0, -.09), s) for x, s in zip(np.linspace(-DX + .55, DX - .55, 5), (1, 1.04, .97, 1.03, 1))], feat=ft, dens=.8)
    rl = []
    for z, r_, in ((ZD + HP - .08, .066), (ZD + .60, .052)):
        q = [D(DX - .09, DY0 + .18, z + .02), D(DX - .10, -.1, z - .02), D(DX - .09, DY1 - .14, z), D(DX - .16, DY1 - .09, z), D(0, DY1 - .10, z - .025), D(-DX + .16, DY1 - .09, z), D(-DX + .09, DY1 - .14, z), D(-DX + .10, -.1, z - .02), D(-DX + .09, DY0 + .18, z + .02)]; rl.append((sweep(Path(q, straight=True), [(0, 0), (0, r_ * .8), (.012, r_ * 1.3), (.03, r_), (.97, r_), (.988, r_ * 1.3), (1, r_ * .8), (1, 0)], xs=lambda a, t: 1 + .08 * np.sin(70 * t)), 'Deck'))
    kv = rl[0][0].kv; G.add('Rail', None, ((7, np.unique(np.r_[kv, np.linspace(.05, .95, 15), .345, .365, .635, .655])), (5, np.unique(np.r_[kv[[0, 1, 2, 5, 6, 7]], .17, .345, .365, .5, .635, .655, .83])), (4, [0, .005, .355, .645, .995, 1]), (3, [0, .005, .355, .645, .995, 1])), AMBER_, None, inst=rl, feat=lambda u, v: dict(edge=.05, growth=np.sin(v * 200)), dens=.9)
    zt = ZD + HP - .14; hang(G, 'SideCloth', [(drape(D(DX + .02, DY1 - .16, zt), D(DX + .02, DY0 + .26, zt), .80, (1, 0, 0), seed=1), 'Deck')], two=True, a=17, b=8); hang(G, 'BackCloth', [(drape(D(-DX + .22, DY1 + .06, zt), D(DX - .22, DY1 + .06, zt), .80, (0, 1, 0), seed=3), 'Deck')], a=17, b=8)
    ch, ob, cu = [], [], []
    for y, hg, ln in ((DY0 + .13, 6.95, 0), (DY1 - .10, 6.72, .42)):
        b = D(DX - .03, y, ZD); t = D(DX - .52, y + ln, hg); f = spike(b, t, .155, bend=(.10, 0, 0), sink=.10, flare=.05, tip_r=.035, n=12, xs=lambda a, s: 1 + .05 * np.abs(np.sin(s * 15)) * (1 - s)); ch.append((f, 'Deck')); ob.append((blob(t + V(0, 0, .10), V(.135, .135, .165), xs=lambda p: 1 + .04 * np.sin(6 * p[..., 0] + 5 * p[..., 2])), 'Deck'))
        for a in (0, 2.09, 4.19): dr = V(np.cos(a), np.sin(a), 0); cu.append((spike(t + dr * .02 - V(0, 0, .06), t + dr * .10 + V(0, 0, .20), .030, bend=dr * .35, sink=.03, tip_r=.004, n=6), 'Deck'))
    spikes(G, 'Cornerhorn', ch, HORN, two=True, nu=10, nv=9, l3=True); G.add2('Orb', None, ((12, 8), (9, 6), (6, 4), (4, 3)), sc(sac_mat(glow=1.0, hi='#cdeb7a'), 1.6), None, inst=ob, dens=1.0); spikes(G, 'Orbclaw', cu, HORN, two=True, nu=5, nv=4, l2=False)
    bp = sweep(Path([D(1.86, 1.45, ZD - .12), D(1.88, 1.46, 5.3), D(1.86, 1.45, 6.24)]), [(0, 0), (0, .085), (.06, .095), (.10, .062), (.5, .052), (.92, .044), (.95, .075), (.985, .070), (1, 0)]); G.add2('Bannerpole', bp, ((8, bp.kv), (5, bp.kv[[0, 1, 3, 5, 6, 8]]), (4, bp.kv[[0, 1, 7, 8]]), (3, bp.kv[[0, 1, 7, 8]])), AMBER_, 'Deck', feat=lambda u, v: dict(edge=.05, growth=np.sin(v * 90)), dens=.8)
    hang(G, 'Banner', [(drape(D(1.86, 1.42, 6.12), D(1.86, .72, 6.12), 1.06, (1, 0, 0), seed=2, ties=2, tail=.28, belly=.02), 'Banner.L')], two=True, a=8, b=9, dens=1.0)
    br = sweep(Path([D(1.86, 1.50, 6.14), D(1.86, .68, 6.13)]), [(0, 0), (0, .03), (.5, .026), (.95, .034), (1, 0)]); G.add2('Bannerarm', br, ((6, br.kv), (4, br.kv[[0, 1, 3, 4]]), (3, br.kv[[0, 1, 3, 4]]), None), HORN, 'Banner.L', feat=lambda u, v: dict(t=v), dens=.7)

def ramp(G):
    # ---- the boarding ramp, standing: walking face to the rear (+y), painted plates on the outer face
    r = np.random.default_rng(6); n = 10; pw = 2 * RW / n; X = V(1, 0, 0)
    xs_ = [-RW + pw * (i + .5) for i in range(n)]; j = lambda s=.01: r.uniform(-s, s)
    boards(G, 'RampPlank', [(board(D(x, HY + j(), Z1 + .02), D(x + j(), HY + j(), Z2 - .02 + j(.02)), pw - .022, .17, X, warp=.012, seed=i), 'Ramp1') for i, x in enumerate(xs_)], RESIN, n=4, l2=False, l3=False)
    boards(G, 'TipPlank', [(board(D(x, HY + j(), Z2 + .03), D(x + j(), HY + j(), Z3 + j(.05)), pw - .022, .15, X, taper=.06, warp=.012, seed=i + 20), 'Ramp2') for i, x in enumerate(xs_)], RESIN, n=3, l2=False, l3=False)
    far_box(G, 'RampFar', D(0, HY, (Z1 + Z2) / 2), (2 * RW, .17, Z2 - Z1), RESIN, 'Ramp1'); far_box(G, 'TipFar', D(0, HY, (Z2 + Z3) / 2), (2 * RW, .15, Z3 - Z2), RESIN, 'Ramp2')
    tr = lambda z, b, w=.13, x=RW + .04, y=HY + .115: (board(D(-x, y, z), D(x, y, z), w, .09, V(0, 0, 1), warp=.03, seed=z), b)     # treads: grip for the feet
    boards(G, 'Tread', [tr(z, 'Ramp1') for z in np.linspace(Z1 + .16, Z2 - .12, 6)] + [tr(z, 'Ramp2') for z in np.linspace(Z2 + .14, Z3 - .16, 4)], SHELL(), n=2, l2=False, l3=False, dens=.8)
    st = lambda x, a, b, bn: (sweep(Path([D(x, HY - .09, a), D(x, HY - .15, (a + b) / 2), D(x, HY - .09, b)]), [(0, 0), (0, .050), (.06, .075), (.14, .055), (.86, .055), (.94, .075), (1, .050), (1, 0)], xs=ridged(3, .1)), bn)
    sv = [st(x, Z1 + .03, Z2 - .03, 'Ramp1') for x in (-1.70, -.86, 0, .86, 1.70)] + [st(x, Z2 + .04, Z3 - .06, 'Ramp2') for x in (-1.70, -.86, 0, .86, 1.70)]; kv = sv[0][0].kv
    G.add('Strake', None, ((6, kv), (4, kv[[0, 1, 2, 5, 6, 7]]), (3, kv[[0, 1, 6, 7]]), None), AMBER_, None, inst=sv, feat=lambda u, v: dict(edge=.06, growth=np.sin(v * 60)), dens=.8)
    paint_ = lambda c: smooth(.035, .055, c.get('edge') + .02 * noise(c.P, 9, 2, 2))
    def shieldlet(x, z, w, h, b):      # lapped shell plates painted in the team colour
        def P(v, t): q = 2 * t - 1; return np.stack([x + w / 2 * q * (1 - .10 * v ** 3), HY - .125 - .055 * (1 - q * q) - .045 * v + .012 * np.sin(9 * q), z + h * (.5 - v) - .05 * h * (1 - q * q) * v], -1)
        def Q(v, t): n_ = plate_normal(P, v, t); return P(v, t), n_ * np.where(n_[..., 1:2] < 0, 1, -1)
        f = slab(Q, .055, share=.72, edge=.06, edge_s=.08); f.feat = lambda u, v: (lambda t: dict(edge=np.minimum(np.minimum(t, 1 - t) * w, np.minimum(v, 1 - v) * h), v=v, t=t, inner=(u > .72) * 1.0, growth=np.sin(v * 16) * .5))(np.where(u <= .72, u / .72, 1 - (u - .72) / .28)); return (f, b)
    pl = [shieldlet(x, z, .82, .58, 'Ramp1') for z in (Z1 + .46, Z1 + .96, Z1 + 1.42) for x in (-1.28, -.43, .43, 1.28)][::-1] + [shieldlet(x, z, .82, .50, 'Ramp2') for z in (Z2 + .34, Z2 + .78) for x in (-1.28, -.43, .43, 1.28)][::-1]
    f = pl[0][0]; G.add('RampPlate', None, (([0, .01, .05, .2, .36, .52, .67, .71, .72, 1], [0, .015, .08, .5, .92, .985, 1]), ([0, .04, .36, .68, .72, 1], [0, .08, .92, 1]), None, None), SHELL(team=lambda c: paint_(c) * (1 - c.get('inner'))), None, inst=pl, feat=f.feat, dens=.8)
    for z, h, b in ((Z1 + .94, 1.44, 'Ramp1'), (Z2 + .56, .92, 'Ramp2')): far_box(G, 'Far' + b, D(0, HY - .13, z), (3.36, .09, h), SHELL(team=lambda c: smooth(.05, .07, c.get('edge'))), b)
    th = [(spike(D(x, HY, Z3 - .06), D(x + .02 * np.sign(x), HY + .06, Z3 + .20), .085, bend=(0, .2, 0), sink=.08, flare=.02, tip_r=.006, n=7), 'Ramp2') for x in np.linspace(-1.6, 1.6, 9)]; spikes(G, 'Ramptooth', th, HORN, nu=6, nv=4)
    # wing leaves, folded back along the ramp's sides
    wb = [(board(D(RW, HY + .02 + j(.02), z), D(RW, HY + 1.48 + j(.04), z + j()), .255, .13, V(0, 0, 1), warp=.014, seed=k + 40), 'Wing.L') for k, z in enumerate(np.linspace(Z2 + .17, Z3 - .17, 4))]; boards(G, 'WingPlank', wb, RESIN, two=True, n=3, l2=False, l3=False)
    far_box(G, 'WingFarL', D(RW, HY + .75, (Z2 + Z3) / 2), (.13, 1.46, 1.10), RESIN, 'Wing.L'); far_box(G, 'WingFarR', D(-RW, HY + .75, (Z2 + Z3) / 2), (.13, 1.46, 1.10), RESIN, 'Wing.R')
    boards(G, 'WingRib', [(board(D(RW + .09, HY + y, Z2 + .04), D(RW + .09, HY + y, Z3 - .03), .13, .08, V(0, 1, 0), warp=.03, seed=y), 'Wing.L') for y in (.16, .60, 1.04, 1.40)], SHELL(), two=True, n=3, l2=True, l3=False, dens=.8)
    def wp(y, w, z=(Z2 + Z3) / 2, h=.46):
        def P(v, t): q = 2 * t - 1; return np.stack([RW + .125 + .035 * (1 - q * q) + .02 * v, HY + y + w / 2 * q, z + h * (.5 - v)], -1)
        def Q(v, t): n_ = plate_normal(P, v, t); return P(v, t), n_ * np.where(n_[..., :1] > 0, 1, -1)
        f = slab(Q, .05, share=.72, edge=.06, edge_s=.08); f.feat = lambda u, v: (lambda t: dict(edge=np.minimum(np.minimum(t, 1 - t) * w, np.minimum(v, 1 - v) * h), v=v, t=t, inner=(u > .72) * 1.0))(np.where(u <= .72, u / .72, 1 - (u - .72) / .28)); return (f, 'Wing.L')
    wps = [wp(.42, .66), wp(1.08, .62)]; G.add2('WingPlate', None, (([0, .01, .05, .2, .36, .52, .67, .71, .72, 1], [0, .015, .08, .92, .985, 1]), ([0, .04, .36, .68, .72, 1], [0, .08, .92, 1]), ([0, .36, .72, 1], [0, 1]), ([0, .72, 1], [0, 1])), SHELL(team=lambda c: paint_(c) * (1 - c.get('inner'))), None, inst=wps, feat=wps[0][0].feat, dens=.8)
def make(name='climbing-hulk'):
    G = Giant(name, 'siege/brood/climbing-hulk/climbing-hulk.glb'); G.ao_off = .03; body(G); limbs(G); deck(G); ramp(G); return G
def dock(G, up=79.0, tip=9.0, leg=15.0):
    """The ramp lands above a 4.37 m parapet: the first half rises 11 degrees, the tip lies level. It used to slope 18 degrees down
    through it. Same timing; the forelegs rise with it and still grip its end."""
    from creature_kit import qmul, qmat
    c = Clips(G.rig); G.rig = (c.j, c.bin); q = c.track('Attack', 'Ramp1', 'rotation'); n = len(q); a = 2 * np.arctan2(q[:, 0].astype(float), q[:, 3]); w = smooth(np.radians(45), np.radians(105), a); top = a.max()
    a2 = np.where(a > 0, a * np.radians(up) / top, a); q[:] = np.stack([np.sin(a2 / 2), 0 * a, 0 * a, np.cos(a2 / 2)], -1)
    q = c.track('Attack', 'Ramp2', 'rotation'); b = 2 * np.arctan2(q[:, 0].astype(float), q[:, 3]) + np.radians(tip) * w; q[:] = np.stack([np.sin(b / 2), 0 * b, 0 * b, np.cos(b / 2)], -1)
    for s in 'LR':
        nm = f'{s}1.femur'; q = c.track('Attack', nm, 'rotation'); p = c.parent[c.name[nm]]
        for f in range(n):
            R = c.pose('Attack', f)[p][:3, :3]; R = R / np.linalg.norm(R, axis=0); ax = R.T @ V(-1, 0, 0); h = np.radians(leg) * w[f] / 2; q[f] = qmul(np.r_[ax * np.sin(h), np.cos(h)][None], q[f].astype(float)[None])[0]
def clips(G): settle(G); dock(G)
if __name__ == '__main__': g = make(); clips(g); g.main()
