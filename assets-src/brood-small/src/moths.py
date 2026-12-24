"""Drone-Moths: giant furred moths with plumed feelers, big lime-lit eyes, barred and scaled wings with eyespots and a team
band, dangling legs and a spore sac under the abdomen.    python moths.py OUT_DIR [-v]"""
from bugkit import *
S = .95; cr = Bug('moths', S); D = cr.D
DK = dict(lo='#24150c', hi='#6a4526', tip='#b98f5c'); PALE = dict(lo='#7a5a34', hi='#d8bc8a', tip='#f6e8c8')
hf = tube(cr, 'Head', [D(0, -.20, .625), D(0, -.31, .625), D(0, -.42, .605)], [(0, 0), (0, .08 * S), (.12, .105 * S), (.45, .115 * S), (.8, .085 * S), (.96, .045 * S), (1, .02 * S), (1, 0)], fur_mat(**DK), 'Head', lods=((18, 10), (12, 6), (7, 4), (5, 2)), dens=1.0)
ANT = chitin(tone=('#3a2414', '#7a5228'), rim=0, pit=.008, pit_h=.0003, mud=0)
for s, sx in SIDES:
    eye(cr, s, sx, D(sx * .076, -.345, .64), V(.052, .074, .074) * S, -22, socket=fur_mat(**DK, h=.002), lods=((18, 12), (11, 7), (6, 4), (4, 2)), lid=.13)
    a = [D(sx * .055, -.375, .705), D(sx * .10, -.45, .80), D(sx * .14, -.52, .88)]; b = [D(sx * .14, -.52, .88), D(sx * .22, -.65, .94), D(sx * .30, -.78, .96)]
    f1 = sweep(Path(a), [(0, 0), (0, .016 * S), (.1, .020 * S), (.25, .013 * S), (1, .012 * S), (1.02, 0)]); cr.add('Scape' + s, f1, ((6, f1.kv), (4, f1.kv[[0, 1, 4, -1]]), None, None), ANT, f'Ant.{s}1', feat=lambda u, v: dict(edge=.03))
    p2 = Path(b); f2 = sweep(p2, [(-.02, 0), (-.02, .011 * S), (.5, .008 * S), (.97, .004 * S), (1, 0)]); cr.add('Shaft' + s, f2, ((5, [0, .02, .2, .4, .6, .8, .97, 1]), (4, [0, .03, .5, .97, 1]), None, None), ANT, f'Ant.{s}2', feat=lambda u, v: dict(edge=.03))
    far_tube(cr, 'FarAnt' + s, [a[0], a[-1], b[-1]], [.018 * S, .016 * S, .012 * S], [f'Ant.{s}1', f'Ant.{s}2'], ANT, (3, False), 3, bl=.02, dens=.4)
    # the plume: a leaf-shaped comb each side; close up it is separate barbs, further off a thin leaf
    bb = []
    for j in range(17):
        t = .03 + .92 * j / 16; C, d, sd, U = p2.at(np.array(t)); ln = .105 * S * np.sin(np.pi * (.12 + .82 * t)) ** .8
        for g in (1, -1): dr = unit(sd * g * .9 + d * .65 - U * .12); bb.append((spike(C, C + dr * ln, .0042 * S, bend=d * .16 - U * .05, tip_r=.0012, n=4, flat=.8), f'Ant.{s}2'))
    cr.add('Barb' + s, bb[0][0], ((3, skn(bb[0][0], [.55])), (3, [0, .3, 1]), None, None), fur_mat(**PALE, h=.0005), f'Ant.{s}2', inst=bb, feat=lambda u, v: dict(t=v, len=.1), dens=1.2)
    def leaf(v, t, p2=p2): C, d, sd, U = p2.at(v); w = .080 * S * np.sin(np.pi * clamp(.10 + .84 * v)) ** .8; x = (t - .5) * 2; return C + sd * (x * w)[..., None] + d * (np.abs(x) * w * .6)[..., None] - U * (.012 * x * x)[..., None]
    def Ql(v, t, f=leaf): n = plate_normal(f, v, t); return f(v, t), n * np.sign(n[..., 2:3])
    def lm(c, m=fur_mat(**PALE, h=.0008)): r = m(c); _tl.far = True; st = smooth(-.2, .4, np.sin(c.v * 100 + 14 * np.abs(c.get('x')))); r['col'] = r['col'] * (.45 + .55 * st)[..., None]; return r
    from bugkit import _tl
    lf = slab(Ql, .014 * S, share=.5, edge=.1, edge_s=.05); lf.sheet = True
    cr.add('Leaf' + s, lf, (None, None, ([0, .25, .5, .75, 1], [0, .15, .5, .85, 1]), ([0, .25, .5, .75, 1], [0, .4, 1])), lm, f'Ant.{s}2', feat=lambda u, v: dict(t=v, len=.3, x=np.where(u < .5, u * 4 - 1, 3 - u * 4)), dens=.7)
# coiled tongue
an = np.linspace(0, 3.6 * np.pi, 30); rr = .042 * (1 - an / an[-1] * .72); pr_ = [D(0, -.455 - np.cos(q + .5) * r, .535 - np.sin(q + .5) * r) for q, r in zip(an, rr)]; tq = sweep(Path([D(0, -.40, .60)] + pr_, up=(1, 0, 0)), [(0, 0), (0, .014 * S), (.3, .011 * S), (.95, .005 * S), (1, 0)])
cr.add('Tongue', tq, ((6, 34), (4, 18), None, None), horn_mat('#5a2a0d', '#d8963c', rings=30), 'Head', feat=lambda u, v: dict(t=v * .6), dens=.8)
BODY = fur_mat(**DK, freq=44)
th = tube(cr, 'Thorax', [D(0, -.26, .635), D(0, -.12, .635), D(0, .06, .620), D(0, .24, .585)], [(0, 0), (0, .07 * S), (.12, .125 * S), (.4, .160 * S), (.7, .148 * S), (.95, .09 * S), (1, .05 * S), (1, 0)], BODY, 'Thorax', lods=((22, 13), (14, 8), (8, 5), (6, 3)), rx=1.0, ry=.94, dens=.9)
# abdomen: furred rings, two in team colour
def gt(c): i = c.get('i'); f = c.get('f'); return np.isin(i, (2, 4)) * smooth(.05, .15, f) * smooth(1.0, .92, f) * (1 - .8 * smooth(-.45, -.8, np.sin(2 * np.pi * c.u)))
AP = Path([D(0, .14, .59), D(0, .40, .555), D(0, .72, .49), D(0, 1.02, .405)]); AR = lambda t: .135 * S * np.sin(np.pi * (.17 + .76 * clamp(t))) ** .6
NB = 7
def ab(u, v):
    a = 2 * np.pi * u; t = clamp(v); C, d, sd, U = AP.at(t); f = np.mod(t * NB, 1.0); r = AR(t) * (.90 + .13 * f ** .7 * smooth(1.0, .9, f)) * smooth(-.012, .03, v) * smooth(1.01, .96, v) * ((v > 0) & (v < 1)); return C + sd * (r * np.cos(a))[..., None] + U * (r * np.sin(a))[..., None]
kn = lambda loc: np.unique(np.round(np.r_[0, .012, [(k + x) / NB for k in range(NB) for x in loc], .985, 1], 4))
_g = fur_mat(**DK, freq=44, team=gt); cr.add('Abdomen', ab, ((20, kn((.04, .5, .88))), (13, kn((.05, .88))), (8, [0, .015, .13, .3, .42, .57, .71, .88, 1]), (6, [0, .03, .35, .7, 1])), _g, 'Abd', feat=lambda u, v: dict(t=v, len=AP.length, i=clamp(np.floor(v * NB), 0, NB - 1), f=np.mod(v * NB, 1.0)), dens=1.0)
# tufts: real strands standing off the body so the outline is hairy
def strand(pal):         # one lock of fur: matt, dark at the root, pale at the tip
    def m(c):
        n = noise(np.stack([np.cos(2 * np.pi * c.u) * 3, np.sin(2 * np.pi * c.u) * 3, c.v * .8], -1), 2.0, 3, 3); k = clamp(c.v + .18 * n); col = mix(mix(srgb(pal['lo']), srgb(pal['hi']), smooth(0, .55, k)), srgb(pal['tip']), smooth(.55, 1.05, k)); return out(c, n * .0006, col, .82)
    return m
def tuft(name, f, uv, L, r, bone, pal, lean, seed): hairs(cr, name, f, uv, L, r, bone, mat=strand(pal), lean=lean, seed=seed, l1=False)
g = np.random.default_rng(8); tuft('TuftT', th, np.c_[g.uniform(0, 1, 230), g.uniform(.06, .9, 230)],   .085 * S, .0062 * S, 'Thorax', DK, 1.7, 1); tuft('TuftA', ab, np.c_[g.uniform(0, 1, 170), g.uniform(.05, .97, 170)], .070 * S, .0056 * S, 'Abd', DK, 2.0, 2); tuft('TuftH', hf, np.c_[g.uniform(0, 1, 70), g.uniform(.1, .75, 70)], .055 * S, .0050 * S, 'Head', DK, 1.2, 3)
def rf(u, v):            # collar ruff
    a = 2 * np.pi * u; vv = np.array([0, .15, .45, .62, .8, 1]); r = np.interp(v, vv, [.07, .13, .165, .150, .115, .06]); y = np.interp(v, vv, [-.255, -.27, -.225, -.165, -.13, -.16]); r = r * (1 + .05 * np.sin(9 * a) + .03 * np.sin(17 * a + 1)) * ((v > 0) & (v < 1)); return S * np.stack([r * np.cos(a) * 1.02, y, .640 + r * np.sin(a) * .95], -1)
cr.add('Ruff', rf, ((26, [0, .02, .15, .3, .45, .62, .8, .98, 1]), (15, [0, .02, .2, .45, .7, .98, 1]), (8, [0, .02, .45, .98, 1]), None), fur_mat(**PALE, freq=48), 'Thorax', feat=lambda u, v: dict(t=v, len=.3), dens=.9)
tuft('TuftR', rf, np.c_[np.linspace(0, .995, 110), np.random.default_rng(4).uniform(.15, .7, 110)], .090 * S, .0064 * S, 'Thorax', PALE, 1.3, 5)
# spore sac
bf = blob(D(0, .55, .385), V(.118, .180, .115) * S, bump=lambda p: 1 + .04 * np.sin(5 * p[..., 0] + 6 * p[..., 1]) + .05 * np.sin(9 * p[..., 1])); cr.add('Spores', bf, ((20, 12), (13, 7), (8, 5), (6, 3)), sac_mat(glow=.55, cell=.03), 'Abd', dens=1.0)
rp = [D(.102 * np.cos(a), .55 + .150 * np.sin(a), .455 - .02 * np.sin(a)) for a in np.linspace(0, 2 * np.pi, 21)]; cr.add('SacRing', sweep(Path(rp), [(0, .018 * S), (.5, .021 * S), (1, .018 * S)]), ((6, 20), (5, 12), None, None), chitin(tone=('#8a4614', '#cf8a30'), rim=0, pit=.010, pit_h=.0004, mud=0), 'Abd', feat=lambda u, v: dict(edge=.05, growth=np.sin(v * 120)), dens=.7)

# ---- wings. A wing is a thin scaled sheet: s from root to tip, x across the chord (0 front edge, 1 back edge)
def wing_mat(kind):
    def m(c):
        s, x, P = c.get('s'), c.get('x'), c.P; n1 = noise(P, 5, 1, 3); n2 = noise(P, 18, 2, 3); w = s + .05 * n1 + .012 * n2 + .05 * np.sin(x * 9) * s; under = c.get('under')
        U_, C_, B_, K_ = srgb('#4a2d17'), srgb('#d9bd8c'), srgb('#9c6a35'), srgb('#1c100a')
        fan = np.abs(np.mod(c.get('ang') * 9, 1) - .5); ve = smooth(.44, .49, fan) * smooth(.02, .15, s)                    # veins fan out from the root
        col = mix(U_, B_, clamp(.45 + .35 * n1 + .5 * smooth(.0, .5, x) * (1 - s))); bar = lambda a, b, e=.018: smooth(a - e, a + e, w) * smooth(b + e, b - e, w)
        if kind == 'fore':
            col = mix(col, C_, bar(.20, .27) * .9); col = mix(col, K_, bar(.27, .30) * .85); col = mix(col, C_, bar(.63, .68) * .95); col = mix(col, K_, np.maximum(bar(.60, .63), bar(.86, .89)) * .85); tm = bar(.69, .85); ec = (.47, .42, .115, .15); lo = .88
        else:
            col = mix(srgb('#6a4726'), srgb('#c9a066'), clamp(.4 + .3 * n1 + .5 * s)); col = mix(col, K_, bar(.60, .65) * .8); col = mix(col, C_, bar(.65, .74) * .85); tm = 0 * s; ec = (.42, .5, .10, .17); lo = .80
        col = mix(col, mix(K_, U_, .5), smooth(lo, 1.0, w) * .8); fr = smooth(.35, .5, np.abs(np.mod(c.get('ang') * 18, 1) - .5)); col = mix(col, C_, smooth(.955, .97, s) * fr * .9)     # chequered fringe
        d = np.hypot((s - ec[0]) / ec[2], (x - ec[1]) / ec[3]) + .05 * n2; col = mix(col, K_, smooth(1.12, 1.0, d)); col = mix(col, srgb('#c98a3a'), smooth(1.0, .93, d) * smooth(.74, .80, d)); g = smooth(.62, .5, d); col = mix(col, srgb('#8fce45'), g); col = mix(col, K_, smooth(.26, .18, d)); g = g * (1 - smooth(.26, .18, d))
        rowp = c.get('chordm') * 230 + s * 60; sc = np.abs(np.sin(s * 210 + 1.2 * np.sin(rowp))); str_ = noise(np.stack([s * 9, c.get('ang') * 60, 0 * s], -1), 1.0, 3, 3); col = col * (.80 + .22 * sc + .16 * str_)[..., None]; col = mix(col, srgb('#2c190d'), ve * .6)
        col = mix(col, mix(col, srgb('#b08a58'), .6), under * .8); g = g * (1 - .6 * under); worn = smooth(.5, .8, noise(P, 14, 4, 3)); tm = tm * (1 - .8 * worn) * (1 - .7 * ve); col = mix(col, (.62 + .2 * sc + .12 * str_)[..., None] * np.ones(3), tm)
        return out(c, sc * .0004 + ve * .0016 + str_ * .0004, col, .66 + .12 * n2 - .08 * ve, team=tm, emis=(g * .55)[..., None] * srgb(LIME))
    return m
def wing(name, s_, sx, root, tip, front, back, th_, bone, mat, lods, camber):
    """front(s), back(s): chord edges (metres ahead of and behind the root-tip line)."""
    root, tip = D(*root), D(*tip); X = V(sx, 1, 1); ax = tip - root
    def P(s, x):
        f, b = front(s) * S, back(s) * S; y = -f + (f + b) * x; p = root + ax * s[..., None]; rip = .010 * S * np.sin(x * 9 * np.pi) * s * smooth(0, .3, x); z = camber * S * np.sin(np.pi * clamp(s)) * (1 - (2 * x - 1) ** 2 * .6) - .05 * S * x * s + rip
        return p + np.stack([.02 * S * 0 * y - .16 * np.abs(y) * smooth(.5, 1, s), y, z], -1)
    def Q(v, t):
        n = plate_normal(P, v, t); return P(v, t) * X, n * np.sign(n[..., 2:3]) * X
    f = slab(Q, lambda v, t: S * (.012 + .014 * np.exp(-(t / .05) ** 2) * (1 - .7 * v) + .010 * smooth(.2, 0, v)), share=.5, edge=.03, edge_s=.02)
    f.sheet = True; g2 = slab(Q, lambda v, t: S * .034, share=.5, edge=.03, edge_s=.02); lods = (*lods[:2], (*lods[2], g2), (*lods[3], g2))
    def ft(u, v): x = np.where(u <= .5, u / .5, 1 - (u - .5) / .5); fr, bk = front(v), back(v); y = -fr + (fr + bk) * x; return dict(s=v, x=x, under=(u > .5) * 1.0, ang=np.arctan2(y, v * np.linalg.norm(ax) / S + .12) / 1.2, chordm=y)
    cr.add(name + s_, f, lods, mat, bone, feat=ft, dens=.62); return f
fF = lambda s: np.interp(s, [0, .1, .4, .75, .92, 1], [.05, .09, .19, .27, .25, .10]); fB = lambda s: np.interp(s, [0, .1, .4, .75, .92, 1], [.08, .22, .40, .36, .22, .02])
hF = lambda s: np.interp(s, [0, .15, .5, .85, 1], [.05, .12, .20, .17, .04]); hB = lambda s: np.interp(s, [0, .15, .5, .85, 1], [.07, .20, .33, .27, .06])
from scipy.interpolate import PchipInterpolator as _P
def sm_(f): x = np.linspace(0, 1, 13); g = ndimage.gaussian_filter1d(f(x), .7, mode='nearest'); p = _P(x, g); return lambda s: p(clamp(s))
fF, fB, hF, hB = map(sm_, (fF, fB, hF, hB))
def both(x): x = np.array(x, float); return np.r_[x * .5, 1 - x[::-1][1:] * .5]          # the same points above and below, so the two faces never cross
V0 = [0, .006, .02, .12, .24, .36, .48, .6, .7, .8, .88, .94, .98, .994, 1]
WL = ((both([0, .015, .05, .15, .3, .5, .7, .85, .97, 1]), V0), (both([0, .02, .25, .5, .8, 1]), [0, .02, .2, .4, .6, .8, .92, .985, 1]), (both([0, .3, .65, 1]), [0, .02, .3, .6, .85, .97, 1]), (both([0, .5, 1]), [0, .04, .5, .9, 1]))
for s, sx in SIDES:
    wing('Fore', s, sx, (.09, -.04, .695), (1.30, .13, .985), fF, fB, 0, f'Wing.{s}', wing_mat('fore'), WL, .05); wing('Hind', s, sx, (.08, .10, .675), (1.03, .43, .825), hF, hB, 0, f'Hind.{s}', wing_mat('hind'), WL, .035)
L = {'1': ((.07, -.14, .54), (.10, -.17, .51), (.18, -.30, .34), (.15, -.36, .14), (.14, -.38, 0)), '2': ((.08, .02, .54), (.11, .02, .51), (.22, 0, .34), (.20, -.04, .14), (.19, -.05, 0)), '3': ((.07, .16, .54), (.10, .18, .51), (.20, .28, .34), (.17, .34, .14), (.16, .36, 0))}
M = leg_mats(shell=('#2a190e', '#6a4526')); M['far'] = M['seg']
for i, p in L.items():
    for s, sx in SIDES: leg(cr, s + i, [D(sx * a, b, c) for a, b, c in p], .029 * S, M, thorns=2, kneecap=.62)
if __name__ == '__main__': cr.main()
