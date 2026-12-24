"""The six Brood towers, 2 x 2: Spine Mound / Spine Bastion, Harpoon Maw / Harpoon Gullet, Acid Bloater / Acid Gorger.
    towers.py OUT [size] [name ...]    All of them aim to the front (-Y while modelling)."""
import sys
from brood_parts import *
from halls import TEAM, PLAIN, DARK, idx, sprout
D = np.radians

def foot(s, up, seed, r=.92):
    """Ground flesh, clutching legs and roots every tower has. up: this is a second level (no stages 1 and 2)."""
    f = '34D' if up else '1234D'; pad(s, r, .16, seed=seed, looks=f, dens=.8)
    leg(s, [(*polar(1.17, a, 0, 3)[:2], a) for a in (-45, 45, 135, 225)], '34D', .72)
    roots(s, [(*polar(.99, a, 0, 3)[:2], a + d) for a, d in ((-72, 10), (-14, -10), (18, 12), (75, -8), (108, 12), (166, -10), (196, 8), (-108, -10))], f, r=.05, reach=.30)
def skirt(s, R, H, n, mats, z0=-.02, top=.6, seed=0, looks='34D', name='skirt', thick=.06, a0=-90, k=1.25):
    """A ring of shield plates leaning in on the foot of a tower."""
    B = body(lambda p, q: np.stack(np.broadcast_arrays((R - (R - R * top) * np.asarray(p) ** 1.5) * squircle(q, 3) * np.cos(q), (R - (R - R * top) * np.asarray(p) ** 1.5) * squircle(q, 3) * np.sin(q), z0 + H * np.asarray(p)), -1), (0, 0, z0 + H * .3)); w = 360 / n / 2 * k
    F = [plate(B, 0, 1, D(a - w), D(a + w), thick=thick, lift=.03, side=.025, wide=SHIELD, wave=.012, seed=seed + i, curl=.03, keel=.03) for i, a in enumerate(a0 + np.arange(n) * 360 / n)]
    for j, m in enumerate(mats): s.add(f'{name}{j}', F[j], m, looks, insts=[(x, looks) for x in F[j + len(mats)::len(mats)]], dens=.95, split=1)
    return B, F
def ringed(team=True, n=3):
    """Horn with raised collars, one of them in the side's colour."""
    H = S.horn(k=1.8)
    def m(c):
        r = H(c); t = np.zeros(c.u.shape)
        for i in range(n):
            q = .16 + .15 * i; e = np.exp(-((c.v - q) / .012) ** 2); r['h'] = r['h'] + e * .014; r['col'] = mix(r['col'], S.srgb('#3a1a0c'), e * .7)
        if team: t = smooth(.17, .18, c.v) * (1 - smooth(.29, .30, c.v)) * smooth(-.75, -.4, noise(c.P, 12, 3, 3)); r['col'] = mix(r['col'], np.ones(3) * .6 * (1 + .12 * noise(c.P, 9, 1, 3))[..., None], t); r['team'] = t
        g = smooth(.955, .985, c.v); r['col'] = mix(r['col'], S.srgb(S.LIME) * .7, g); r['emis'] = r['emis'] + g[..., None] * S.srgb(S.LIME); return r
    return m

def spines(up):
    s = S.Structure('spine-bastion' if up else 'spine-mound', 'tower'); foot(s, up, 11); h0 = 1.15 if up else .85
    f = lathe([(0, h0), (.30, h0 * .98), (.55, h0 * .82), (.74, h0 * .5), (.86, .12), (.84, -.15), (0, -.2)], n=2.6, rm=lobes(3, .03)); s.add('mound', lumpy(f, .03, 3, 4, 3), S.meat(k=2.6, tone=('#45202a', '#9a5a56'), fold=30), '234D' if not up else '34D', dens=.7, imp=.5)
    B, F = skirt(s, .95, h0 * .95, 7, [TEAM(.42, .74, 2.0), PLAIN], top=.55, seed=3); g = np.random.default_rng(12 + up); A, C = [], []
    if up: skirt(s, .72, .95, 5, [PLAIN], z0=.75, top=.58, seed=20, name='upper', looks='4D', a0=-60)
    top = 5.8 if up else 4.2; rings = [(0, 1, top, 0), (.24, 5, top * .80, .34), (.46, 8, top * .60, .72)] + ([(.60, 7, top * .40, .98)] if up else [])
    for ri, (r, n, h, sp) in enumerate(rings):
        for i in range(n):
            a = D(-90 + 360 * i / n + 23 * ri + g.uniform(-6, 6)); d = V(np.cos(a), np.sin(a), 0); hh = h * g.uniform(.92, 1.06) if ri else h - .02; b = d * r + V(0, 0, h0 * (.80 - .32 * ri / 3)); (A if (i + ri) % 2 == 0 else C).append((b, d * (r * .75 + sp * .62) + V(0, 0, hh), (.115 if ri else .15) * (1.15 if up else 1) * (1 - .10 * ri), tuple(d * .10 * (ri > 0) - V(0, 0, 0)), '4D' if ri < 2 else '34D'))
    A[1] = (*A[1][:4], '4'); C[0] = (*C[0][:4], '4' if C[0][4] == '4D' else '34'); C[3] = (*C[3][:4], C[3][4].replace('D', ''))
    A.append((*A[1][:4], 'D', (None, jag(3, .42, .04)))); C += [(*C[0][:4], 'D', (None, jag(4, .30, .04))), (*C[3][:4], 'D', (None, jag(5, .5, .04)))]
    horns(s, A, A[0][4], 'spineA', mat=ringed(True), split=2, dens=1.1); horns(s, C, C[0][4], 'spineC', mat=ringed(False), split=2, dens=1.1)
    # spent spines growing back, sacs at the root
    eggs(s, clutch(polar(.70, -120, h0 * .55, 2.4), .075, 4, 2) + clutch(polar(.70, 60, h0 * .55, 2.4), .075, 4, 3), '34D', 'rootegg')
    BB = dome(.82, 2.0 if up else 1.5, .82, z0=0)
    if up: horns(s, [(polar(.55, a, .9, 2), polar(.72, a, 2.0, 2), .09, (0, 0, 0)) for a in (-60, 12, 84, 156, 228)], '3', 'bud', split=0); idx(s, 'spineA').insts[0].looks = '34D'
    else: sprout(s, BB, [.12, .36, .62, .90], .95, .5, 12, .055, late='2')
    wreck(s, BB, TEAM(k=2.0), 8, n=5, height=.32, dens=.6); q = idx(s, 'spineA'); q.insts += [S.Inst(lay(q.fn, i, to, t), 'R', c) for i, to, t, c in ((4, (.45, -.72), 84, (None, jag(1, .7, .04))), (9, (-.5, -.70), 82, (jag(3, .25, .04), None)), (6, (-.8, .3), 80, None))]; return s

def head(s, c, d, z, looks, name, big=1.0, jaws=3, D_='4D'):
    """A gripping head at the end of a neck: a fleshy collar, hooked jaws round a harpoon."""
    c = np.array(c, float); d = unit(np.array(d, float)); up = unit(V(0, 0, 1) - d * d[2]); sd = np.cross(d, up); k = big
    s.add(name + '_gum', sweep(Path([c - d * .30 * k, c, c + d * .26 * k], up), [(0, 0), (.01, .16 * k), (.25, .25 * k), (.6, .30 * k), (.85, .27 * k), (.97, .22 * k), (1, .17 * k), (.90, .11 * k), (.7, .07 * k), (.68, 0)], xs=lambda a, t: 1 + .04 * np.sin(6 * a)), S.meat(k=1.8, tone=('#5a2030', '#b86f68'), fold=44), looks, dens=1.1, split=1, imp=1.4)
    J, T = [], []
    for i in range(jaws):
        a = np.pi / 2 + 2 * np.pi * i / jaws; r = up * np.sin(a) + sd * np.cos(a); b = c + r * .24 * k + d * .02; m1 = c + r * .47 * k + d * .38 * k; m2 = c + r * .34 * k + d * .78 * k; e = c + r * .10 * k + d * 1.0 * k
        J.append((sweep(Path([b, m1, m2, e], np.cross(d, r)), [(-.05, 0), (-.04, .07 * k), (.05, .115 * k), (.35, .10 * k), (.7, .06 * k), (.93, .022 * k), (1, 0)], rx=.8), looks)); T += [(m1 * .4 + m2 * .6 + r * -.03, m1 * .4 + m2 * .6 - r * .20 * k + d * .05, .03 * k, (0, 0, 0)), (m1 - r * .05, m1 - r * .24 * k + d * .06, .035 * k, (0, 0, 0))]
    s.add(name + '_jaw', J[0][0], S.shell(k=1.6, team=lambda c: smooth(.18, .20, c.v) * (1 - smooth(.36, .38, c.v))), looks, insts=J[1:-1] + [(J[-1][0], looks.replace('D', ''))] + [(J[-1][0], 'D' if 'D' in looks else '', (None, jag(3, .5, .06)))], dens=1.2, keep=True, split=1, umin=4, imp=1.6); horns(s, T, looks, name + '_tooth', split=0, dens=1.2)
    # the harpoon: a barbed bone shaft
    a0, a1 = c - d * .1, c + d * 1.22 * k; s.add(name + '_shaft', sweep(Path([a0, a1], up, straight=True), [(0, 0), (.01, .045 * k), (.80, .038 * k), (.82, .085 * k), (.86, .075 * k), (1, 0)]), S.horn(k=1.4, tip_at=.9), looks, dens=1.0, keep=True, split=1); q = c + d * 1.04 * k
    horns(s, [(q, q + (up * np.sin(a) + sd * np.cos(a)) * .17 * k - d * .20 * k, .03 * k, (0, 0, 0)) for a in np.pi / 2 + np.arange(3) * 2 * np.pi / 3], looks, name + '_barb', split=0, dens=1.2)

def harpoon(up):
    s = S.Structure('harpoon-gullet' if up else 'harpoon-maw', 'tower'); foot(s, up, 12); K_ = 1.22 if up else 1.0; H = 5.3 if up else 4.25; OUT = .08 if up else -.10
    B = dome(.84, 1.75 if up else 1.45, .86, y0=.04, z0=-.05, k=2.6); core(s, B, '34D', dens=.6); F = bands(B, [.05, .28, .52, .76, .95], q=1.55, thick=.065, lift=.04, curl=.07, seed=8)
    s.add('bandA', F[0], PLAIN, '34D', insts=[(F[2], '34D')], dens=.9, split=2); s.add('bandB', F[1], TEAM(k=2.0), '34', insts=[(F[3], '4D')], dens=.9, split=2); s.add('hurt', F[1], S.crack(TEAM(k=2.0), 2, size=.4), 'D', cut=(None, jag(2, .62, .2)), dens=.7)
    # the neck: nested collars bending back, then forward over the front
    P = [V(0, .10, .9), V(0, .50, H * .46), V(0, .56, H * .74), V(0, .30, H * .96), V(0, OUT, H * 1.0)]; p = Path(P, (1, 0, 0)); n = 10 if up else 8; C = []; e = np.linspace(0, 1, n + 1); R0, R1 = .40 * K_, .225 * K_
    sinew = sweep(p, [(0, 0), (.005, R0 * .8), (.5, (R0 + R1) * .40), (.99, R1 * .8), (1, 0)]); s.add('sinew', sinew, S.meat(k=2, tone=('#4a1c28', '#a85a5c'), fold=40), '34D', dens=.7, split=1, imp=.7)
    for i in range(n): ra, rb = R0 + (R1 - R0) * e[i], R0 + (R1 - R0) * e[i + 1]; C.append(sleeve(p, [(0, ra * .90), (.3, ra * .95), (.8, rb * 1.08), (1, rb * 1.18)], e[i], e[i + 1] - .015, lip=.022, depth=.05, xs=lambda A, t, k=i: 1 + .025 * np.sin(4 * A + k)))
    TC = S.shell(k=1.7, team=lambda c: smooth(.30, .34, c.v) * (1 - smooth(.62, .66, c.v))); lk = lambda i: '34D' if i < n // 2 else '4D'
    s.add('collarA', C[0], PLAIN, '34D', insts=[(x, lk(i)) for i, x in enumerate(C) if i % 3 and i], dens=.85, keep=True, umin=5, split=1); s.add('collarT', C[3], TC, lk(3), insts=[(C[i], lk(i)) for i in range(6, n, 3)], dens=.85, keep=True, umin=5, split=1)
    q = P[-1]; head(s, q - V(0, .10, 0), (0, -1, -.05), H, '4D', 'head', 1.15 if up else 1.0, 4 if up else 3)
    fr = [(p.at(np.array(t))[0] + V(x * .15, .05, .05), p.at(np.array(t))[0] + V(x * .28, .32, .30) * K_, .055 * K_, (0, .1, .1), lk(int(t * n))) for t in np.linspace(.12, .85, 6 if up else 5) for x in (-1, 1)]; horns(s, fr, '34D', 'backthorn', split=0)
    if up:       # a second level wears a frill of plates at the neck's root and two bone struts
        FB = body(lambda p_, a: V(0, .14, 1.45) + np.stack(np.broadcast_arrays((.36 + .52 * np.asarray(p_)) * np.cos(a), (.36 + .46 * np.asarray(p_)) * np.sin(a), .75 * np.asarray(p_) ** .7), -1), (0, .14, .9)); G = [plate(FB, 0, 1, D(a - 27), D(a + 27), thick=.06, lift=0, side=.02, wide=SHIELD, seed=i, wave=.01) for i, a in enumerate(np.arange(-60, 300, 45))]
        s.add('frillA', G[0], TEAM(.55, .85, 1.8), '4D', insts=[(x, '4D') for x in G[2::2]], dens=.9); s.add('frillB', G[1], PLAIN, '4D', insts=[(x, '4D') for x in G[3::2]], dens=.9)
        horns(s, [(V(x * .82, .25, .15), V(x * .62, .30, 3.1), .13, (x * .22, .1, 0)) for x in (-1, 1)], '34D', 'strut', split=2)
    s.add('jawrim', plate(body(lambda p_, a: np.stack(np.broadcast_arrays(.52 * np.cos(a), -.80 - .14 * np.asarray(p_), .02 + .55 * np.sin(a) - 0 * a), -1), (0, 0, .2)), -.3, 1, D(8), D(172), thick=.10, lift=.02, keel=0, wave=.01), DARK, '34D', dens=.9)
    s.add('capbud', lumpy(sweep(p, [(.42, 0), (.43, .30), (.52, .36), (.60, .24), (.63, 0)]), .02, 4, 2), S.film_mat(cell=.3), '3', dens=.7)
    eggs(s, clutch((-.72, -.72, .18), .075, 4, 2), '34D', 'footegg')
    if not up: sprout(s, B, [.12, .36, .62, .90], .95, .5, 12, .055, late='2')
    wreck(s, B, TEAM(k=2.0), 9, n=5, height=.34, dens=.6); q = idx(s, 'collarA'); q.insts += [S.Inst(lay(C[i], i, to, t), 'R') for i, to, t in ((1, (.7, -.55), 80), (2, (.25, -.85), 85), (4, (-.75, .2), 75))]; return s

def acid(up):
    s = S.Structure('acid-gorger' if up else 'acid-bloater', 'tower'); foot(s, up, 13); K_ = 1.2 if up else 1.0; zc = 4.05 if up else 3.15; R = .92 if up else .80
    f = lathe([(0, .75), (.34, .74), (.56, .58), (.78, .30), (.88, .06), (.84, -.15), (0, -.2)], n=2.6, rm=lobes(5, .03)); s.add('mound', lumpy(f, .03, 3, 6, 3), S.meat(k=2.6, tone=('#45202a', '#9a5a56'), fold=30), '34D' if up else '234D', dens=.7, imp=.5); skirt(s, .95, .62, 7, [PLAIN, TEAM(.42, .74, 2.0)], top=.62, seed=30)
    # the stalk: a ribbed gullet feeding the bladder
    ring_stack(s, [(0, 0, .5), (.04, .04, 1.1), (-.03, 0, zc * .55), (0, 0, zc - R * .80)], .34 * K_, .26 * K_, 6 if up else 5, '34D', name='gullet')
    bl = lathe([(0, zc + R * 1.04), (R * .35, zc + R * .96), (R * .72, zc + R * .68), (R * .97, zc + R * .12), (R * .93, zc - R * .38), (R * .62, zc - R * .80), (R * .25, zc - R * .99), (0, zc - R * 1.02)], n=2.0, rm=lobes(2, .012)); AM = S.film_mat(tone=('#5f7a1c', '#cdea70'), light=.62, cell=.36); s.add('bladder', lumpy(bl, .025, 2.2, 1, 2), AM, '4D', dens=1.0, imp=1.8, split=2)
    s.add('bud', lumpy(ovoid((0, 0, zc - R * .45), R * .55, R * 1.2), .02, 4, 2), S.film_mat(cell=.3), '3', dens=.7)
    n = 8 if up else 7; ribs = []; legs_ = []
    for i in range(n):
        a = D(-90 + 360 * (i + .5) / n); d = V(np.cos(a), np.sin(a), 0); t = np.linspace(-1.30, 1.36, 7); ribs.append((tube([d * (R * 1.045) * np.cos(x) + V(0, 0, zc + R * 1.06 * np.sin(x)) for x in t], .05 * K_, taper=.75, up=np.cross(d, V(0, 0, 1))), '4D' if i != 1 else '4'))
    ribs.append((ribs[1][0], 'D', (None, jag(2, .35, .05)))); s.add('rib', ribs[0][0], S.horn(k=1.8, tip_at=2), '4D', insts=ribs[1:], dens=1.0, keep=True, split=0, imp=1.4)
    hoop = lambda z, r, w: sweep(Path([(r * np.cos(x), r * np.sin(x), z) for x in np.linspace(0, 2 * np.pi, 33)][:-1] + [(r, 1e-4, z)], (0, 0, 1)), [(0, 0), (.0005, w), (.9995, w), (1, 0)], ry=1.9, rx=.7)
    TB = S.shell(k=1.6, team=lambda c: np.ones(c.u.shape)); s.add('girdle', lathe([(R * .99, zc + .13), (R * 1.03, zc + .15), (R * 1.09, zc + .10), (R * 1.12, zc), (R * 1.09, zc - .10), (R * 1.03, zc - .15), (R * .99, zc - .13), (0, zc - .12)][::1] and [(0, zc + .12), (R * .97, zc + .125), (R * 1.04, zc + .13), (R * 1.09, zc + .08), (R * 1.11, zc), (R * 1.09, zc - .08), (R * 1.04, zc - .13), (R * .97, zc - .125), (0, zc - .12)], n=2.0, rm=lobes(4, .01), soft=False), TB, '4D', dens=.9, split=1, imp=1.4)
    for i, a in enumerate(D(np.array([-45, 45, 135, 225]))):       # four long legs holding the cage up
        d = V(np.cos(a), np.sin(a), 0); legs_.append([d * .92 + V(0, 0, .02), d * 1.12 + V(0, 0, zc * .34), d * 1.02 * R / .8 + V(0, 0, zc * .72), d * R * 1.02 + V(0, 0, zc - R * .30)])
    seg = [];
    for i, P_ in enumerate(legs_):
        p = Path(P_, np.cross(P_[0] * V(1, 1, 0), V(0, 0, 1)))
        for j in range(3): r = (.115 - .018 * j) * K_; seg.append((sleeve(p, [(0, r * .8), (.2, r * 1.05), (.7, r * .9), (1, r * 1.2)], j * .325, j * .325 + .35, lip=.018, depth=.04), '34D' if j < 2 else '4D', j))
    G = [x[:2] for x in seg if x[2] != 1]; s.add('legA', G[0][0], PLAIN, G[0][1], insts=G[1:], dens=1.0, keep=True, umin=4, split=1); G = [x[:2] for x in seg if x[2] == 1]; s.add('legB', G[0][0], S.shell(k=1.6, team=lambda c: smooth(.3, .34, c.v) * (1 - smooth(.62, .66, c.v))), G[0][1], insts=G[1:], dens=1.0, keep=True, umin=4, split=1)
    horns(s, [(P_[k], P_[k] * V(1.18, 1.18, 1) + V(0, 0, .26), .05, (0, 0, -.1)) for k in (2, 1) for P_ in legs_], '4D', 'legthorn', split=0)
    # spouts on top that lob the acid, drips below
    tops = [(0, 0)] + [(.34 * np.cos(x), .34 * np.sin(x)) for x in D(np.arange(3) * 120 - 90)]
    for i, (x, y) in enumerate(tops if up else tops[1:]): h = (.95 if i == 0 and up else .72) * (1 if up else .95); ring_stack(s, [(x * .8, y * .8, zc + R * .86), (x, y, zc + R * .95 + h * .4), (x * 1.25, y * 1.25 - .05, zc + R * .95 + h)], .15, .105, 3, '4D' if i != 1 else '4', name=f'spout{i}', dens=1.0, lip=.018)
    if up:       # two young bladders budding from its sides
        for i, (a, z) in enumerate(((-20, 2.35), (165, 2.0))): c = polar(.62, a, z, 2); s.add(f'young{i}', lumpy(ovoid(c, .34, .78, (np.cos(D(a)) * .4, np.sin(D(a)) * .4, 1)), .015, 5, i), AM, '4D', dens=1.0, imp=1.4, split=1); s.add(f'cord{i}', tube([(0, 0, z - .6), polar(.35, a, z - .55, 2), c - V(0, 0, .3)], .07), S.root_mat(), '4D', split=0)
    s.add('drip', lathe([(0, .19), (.10, .19), (.17, .17), (.14, .10), (0, .10)], c=(.55, -.78), n=2, rm=lobes(3, .15)), S.goo_mat(), '4D', insts=[(lathe([(0, .19), (.08, .19), (.13, .17), (.12, .10), (0, .10)], c=(-.62, -.72), n=2, rm=lobes(5, .15)), '4D')], split=0)
    BB = dome(.86, 2.6, .86, z0=0)
    if not up: sprout(s, BB, [.12, .36, .62, .90], .95, .5, 12, .055, late='2')
    wreck(s, dome(.86, 1.5, .86), TEAM(k=2.0), 10, n=4, height=.3, dens=.6); s.add('burst', lumpy(lathe([(0, .34), (.35, .36), (.6, .27), (.78, .10), (.8, -.05), (0, -.06)], c=(.1, -.1), n=2, rm=lobes(6, .12)), .06, 3, 3), S.crack(AM, 4, size=.4, seep=.3), 'R', dens=.5); q = idx(s, 'rib'); q.insts += [S.Inst(lay(ribs[i][0], i, to, t), 'R') for i, to, t in ((0, (.4, -.4), 20), (3, (-.4, .3), 24), (5, (0, .5), 30))]; q = idx(s, 'legA'); q.insts += [S.Inst(lay(seg[i][0], i, to, 82), 'R') for i, to in ((0, (.8, .5)), (6, (-.8, -.5)))]; return s

ALL = {'spine-mound': lambda: spines(0), 'spine-bastion': lambda: spines(1), 'harpoon-maw': lambda: harpoon(0), 'harpoon-gullet': lambda: harpoon(1), 'acid-bloater': lambda: acid(0), 'acid-gorger': lambda: acid(1)}
def build(n): return ALL[n]()
if __name__ == '__main__':
    for k in sys.argv[3:] or ALL: build(k).build(sys.argv[1], size=int(sys.argv[2]) if len(sys.argv) > 2 else 2048)
