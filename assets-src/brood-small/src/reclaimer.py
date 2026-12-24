"""Reclaimer: a burying beetle in black lacquer with two orange bands, clubbed feelers, crushing jaws, a ringed abdomen
tip, and a bladder of mending ooze lashed to its back.    python reclaimer.py OUT_DIR [-v]"""
from bugkit import *
S = .92; cr = Bug('reclaimer', S); D = cr.D
BLACK = ('#120c0b', '#33201a'); HEAD = chitin(tone=BLACK, rim=.010, pit=.011, pit_h=.0008, mud=.2)
def hx(a, t): up, sd = np.sin(a), np.cos(a); return 1 + .08 * np.exp(-((np.abs(sd) - .85) / .3) ** 2 - ((t - .35) / .15) ** 2) - .07 * np.exp(-((up - 1) / .15) ** 2 - ((t - .55) / .2) ** 2)
hf = tube(cr, 'Head', [D(0, -.42, .41), D(0, -.56, .43), D(0, -.67, .405), D(0, -.765, .36)], [(0, 0), (0, .10 * S), (.12, .150 * S), (.42, .172 * S), (.68, .140 * S), (.88, .090 * S), (.97, .06 * S), (1, .03 * S), (1, 0)], HEAD, 'Head', rx=1.0, ry=.80, xs=hx, lods=((22, 14), (13, 8), (8, 5), (5, 3)), feat=lambda u, t: dict(edge=np.abs(t - .76) * .3 + .003), dens=1.1)
JAW = horn_mat('#3c1a0d', '#b87028', '#150a06', rings=8, tip_at=.65); ANT = chitin(tone=BLACK, rim=.0, pit=.009, pit_h=.0003, mud=0); CLUB = chitin(tone=('#a04a10', '#e8892a'), edge=('#d9a049', '#f0cd8a'), rim=.004, pit=.007, pit_h=.0003, mud=0)
for s, sx in SIDES:
    eye(cr, s, sx, D(sx * .148, -.60, .445), V(.034, .058, .044) * S, -20, socket=chitin(tone=BLACK, rim=0, pit=.008, pit_h=.0004, mud=0))
    jaw(cr, s, sx, D(sx * .085, -.715, .325), D(sx * .010, -.945, .265), .055 * S, (sx * .38, 0, .03), JAW, teeth=3.0, tooth=.45)
    # feelers: a stalk of beads, then a club of flat orange leaves
    p1 = Path([D(sx * .085, -.67, .455), D(sx * .125, -.755, .505), D(sx * .16, -.82, .54)]); f1 = sweep(p1, [(0, 0), (0, .022 * S), (.08, .027 * S), (.18, .018 * S), (.6, .020 * S), (.93, .026 * S), (1.02, .018 * S), (1.03, 0)])
    cr.add('Scape' + s, f1, ((8, f1.kv), (5, f1.kv[[0, 1, 5, -1]]), None, None), ANT, f'Ant.{s}1', feat=lambda u, v: dict(t=v, edge=.03))
    p2 = Path([D(sx * .16, -.82, .54), D(sx * .20, -.90, .56), D(sx * .245, -1.04, .585)]); pr = [(-.03, 0), (-.03, .012 * S)]
    for j in range(4): pr += [(.02 + j * .1, .011 * S), (.07 + j * .1, .0175 * S), (.10 + j * .1, .013 * S)]
    for j in range(4): a = .42 + j * .15; R = (.044, .058, .056, .040)[j] * S; pr += [(a + .01, .012 * S), (a + .045, R * .9), (a + .085, R), (a + .115, R * .75)]
    f2 = sweep(p2, pr + [(1.02, 0)], ry=.72); kv = f2.kv
    def cm(c): a, b = ANT(c), CLUB(c); w = smooth(.40, .43, c.get('t')); return {k: mix(a[k], b[k], w) for k in a}
    cr.add('Club' + s, f2, ((9, kv), (6, kv[[0, 1, 13, 16, 18, 20, 22, 24, 26, 28, -1]]), (5, kv[[0, 1, 13, 20, 28, -1]]), (3, kv[[0, 13, 20, -1]])), cm, f'Ant.{s}2', feat=lambda u, v, f=f2: dict(t=f.t_of(v), edge=.012 * (1 - np.mod((f.t_of(v) - .42) / .15, 1))), dens=1.0)
    far_tube(cr, 'FarAnt' + s, [p1.C[0], p1.C[-1]], [.026 * S, .024 * S], [f'Ant.{s}1'], ANT, (3, False), 3, dens=.4)
    pp = Path([D(sx * .06, -.72, .325), D(sx * .10, -.80, .28), D(sx * .085, -.85, .23)]); cr.add('Palp' + s, sweep(pp, [(0, 0), (0, .014 * S), (.45, .018 * S), (.5, .011 * S), (.55, .017 * S), (.95, .017 * S), (1, 0)]), ((6, 6), (4, 3), None, None), CLUB, 'Head', dens=.8, feat=lambda u, v: dict(edge=.03))
tube(cr, 'Mouth', [D(0, -.69, .33), D(0, -.77, .31), D(0, -.80, .30)], [(0, 0), (0, .06 * S), (.5, .058 * S), (1, .024 * S), (1, 0)], flesh(tone=MOUTH, fold=50, amp=.0014), 'Head', lods=((9, 5), (6, 3), None, None), dens=.6)
def nw(P): h = smooth(-.42 * S, -.54 * S, P[:, 1]); a = smooth(.42 * S, .62 * S, P[:, 1]); return {'Head': h, 'Abd': a, 'Thorax': 1 - h - a}
# underside: hard belly plates with soft folds
bel = rings(cr, 'Belly', [D(0, -.56, .385), D(0, -.30, .39), D(0, .10, .385), D(0, .40, .385), D(0, .66, .385)], lambda t: S * np.interp(t, [0, .12, .4, .8, 1], [.11, .20, .245, .235, .18]), 6, plate_mat(chitin(tone=BLACK, rim=.014, pit=.013, pit_h=.0008, mud=.45), n=6, L=1.2 * S, glow=0), nw, step=.012, tuck=.012, nu=(20, 13, 8, 5), l3=3, rx=1.0, ry=.70, dens=.6)
tube(cr, 'Back', [D(0, -.34, .45), D(0, -.12, .47), D(0, .20, .47), D(0, .52, .43)], [(0, 0), (0, .12 * S), (.25, .235 * S), (.6, .25 * S), (1, .15 * S), (1, 0)], flesh(tone=MOUTH, fold=40, amp=.003), 'Thorax', rx=1.05, ry=.80, lods=((18, 8), (12, 5), (8, 3), (6, 2)), dens=.5)
# neck shield: broad, sculpted, orange-lipped
PC = V(0, -.30, .435); PR = V(.305, .235, .215)
PV = np.array([(0, 0), (.18, .003), (.38, .008), (.58, .014), (.68, .010), (.74, .000), (.80, .000), (.90, .010), (.97, .017), (1.0, .011), (1.004, .0), (.985, -.010), (.92, -.016), (.75, -.022)])
_q = np.c_[PV[:, 0] * .36, PV[:, 1]]; PK = np.r_[0, np.cumsum(np.linalg.norm(np.diff(_q, axis=0), axis=1))]; PK = np.r_[PK / PK[-1] * .97, 1]; PF = np.r_[PV[:, 0], .6]; PH = np.r_[PV[:, 1], -.03]
_a = np.arange(0, 360, 5.0); _d = np.abs((_a + 180) % 360 - 180); _r = ndimage.gaussian_filter1d(np.radians(np.interp(_d, [0, 30, 60, 95, 130, 160, 180], [74, 80, 92, 100, 90, 78, 74])), 2, mode='wrap'); _RA = PchipInterpolator(np.r_[_a, 360], np.r_[_r, _r[0]])
def pron(u, v):
    az = 2 * np.pi * u; ra = _RA(np.degrees(np.mod(az, 2 * np.pi))); f = np.interp(v, PK, PF); h = np.interp(v, PK, PH); th = f * ra; n = np.stack([np.sin(th) * np.sin(az), -np.sin(th) * np.cos(az), np.cos(th)], -1)
    h = h - .014 * np.exp(-(n[..., 0] / .055) ** 2) * smooth(.75, .6, f) - .012 * np.exp(-((n[..., 1] + .12) / .06) ** 2) * smooth(.72, .5, f); p = PC + n * PR + unit(n / PR) * h[..., None]; k = smooth(.97, 1, v)[..., None]; return (p * (1 - k) + V(0, -.30, .46) * k) * S
def pf(u, v): f = np.interp(v, PK, PF); o = v < PK[10]; return dict(f=f, front=o * 1.0, edge=np.where(o, np.maximum(1 - f, 0) * .33, .01), growth=np.sin(f * 50) * smooth(.75, .95, f) * .6, dirt=.5 * np.exp(-((f - .77) / .03) ** 2) * o)
_a1 = chitin(tone=BLACK, rim=.012, pit=.014, pit_h=.0012, mud=.25); _a2 = chitin(tone=('#a04a10', '#e07a20'), edge=('#d9a049', '#f0cd8a'), rim=.010, pit=.012, pit_h=.0007, mud=.25)
def pm(c): a, b = _a1(c), _a2(c); w = smooth(.76, .80, c.get('f') + .02 * noise(c.P, 20, 2, 3)) * c.get('front'); return {k: mix(a[k], b[k], w) for k in a}
cr.add('Pronotum', pron, ((32, PK), (20, PK[[0, 2, 3, 5, 7, 8, 9, 11, 14]]), (11, PK[[0, 2, 5, 8, 10, 14]]), (7, PK[[0, 3, 9, 14]])), pm, 'Thorax', feat=pf, dens=1.0)
# wing-cases: black with two ragged orange bands
ORANGE = chitin(tone=('#a8480c', '#e8842a'), edge=('#8a4a12', '#e0a044'), rim=.012, pit=.013, pit_h=.0007, mud=.12, ribs=furrows); INK = chitin(tone=BLACK, edge=('#8a4a12', '#e0a044'), rim=.012, pit=.013, pit_h=.0007, mud=.12, ribs=furrows)
def el(c):
    a, b = INK(c), ORANGE(c); s = c.get('s') + .035 * np.sin(c.get('t') * 13) + .02 * noise(c.P, 14, 2, 3); w = np.maximum(smooth(.14, .17, s) * smooth(.36, .33, s), smooth(.62, .65, s) * smooth(.83, .80, s)) * smooth(.03, .09, c.get('t')) * (1 - c.get('inner')); return {k: mix(a[k], b[k], w) for k in a}
for s, sx in SIDES: wingcase(cr, 'Elytron' + s, sx, -.13 * S, .70 * S, lambda v: S * (.425 - .02 * v), .335 * S, .285 * S, lambda v: np.interp(v, [0, .12, .4, .8, .95, 1], [.80, .95, 1.03, .96, .82, .74]), 88.5, lambda v: 4 + 14 * smooth(.8, 1, v), .022 * S, el, 'Thorax', dens=1.0)
AR = lambda t: .205 * S * np.interp(t, [0, .3, .7, 1], [1.0, .92, .66, .14])
gas = rings(cr, 'Tail', [D(0, .50, .41), D(0, .75, .40), D(0, 1.05, .335)], AR, 5, plate_mat(chitin(tone=BLACK, rim=.013, pit=.012, pit_h=.0007, mud=.2, team=bands_of((2, 4), .2)), n=5, L=.56 * S, glow=.4, spiracle=.17 * S), 'Abd', step=.012, tuck=.013, nu=(20, 13, 8, 6), l3=3, ry=.80, dens=1.0)
# the ooze bladder
BC = D(0, .15, .775)
def lump(p): return 1 + .13 * np.exp(-((p - unit(V(.6, -.5, .62))) ** 2).sum(-1) / .16) + .11 * np.exp(-((p - unit(V(-.6, .5, .62))) ** 2).sum(-1) / .14) + .04 * np.sin(4 * p[..., 0] + 5 * p[..., 1])
bf = blob(BC, V(.25, .315, .185) * S, bump=lump); cr.add('Bladder', bf, ((28, 16), (17, 10), (10, 6), (7, 4)), sac_mat(glow=.42, cell=.06), 'Sac', dens=1.0)
# sinew lashings over it and the ring it sits in
it = []
for k, y in enumerate((-.32, .10, .50)):
    al = np.linspace(-.62, np.pi + .62, 17); d = np.stack([np.cos(al) * np.sqrt(1 - y * y), 0 * al + y + .06 * np.sin(al * 2 + k), np.sin(al) * np.sqrt(1 - y * y)], -1); d = unit(d); pts = BC + d * V(.25, .315, .185) * S * lump(d)[:, None] - d * .002
    it.append((sweep(Path(pts, up=(0, 1, 0)), [(0, 0), (0, .014 * S), (.3, .0095 * S), (.5, .012 * S), (.7, .0095 * S), (1, .014 * S), (1, 0)]), 'Sac'))
cr.add('Lashing', it[0][0], ((6, np.r_[0, np.linspace(.02, .98, 15), 1]), (4, np.r_[0, np.linspace(.03, .97, 9), 1]), (3, [0, .05, .25, .5, .75, .95, 1]), None), flesh(tone=('#3a1c22', '#a0605a'), fold=50, amp=.0008), 'Sac', inst=it, feat=lambda u, v: dict(len=.6), dens=.8)
rp = [BC + V(.245 * np.cos(a), .305 * np.sin(a), -.10 + .012 * np.sin(5 * a)) * S for a in np.linspace(0, 2 * np.pi, 25)]
cr.add('Ring', sweep(Path(rp), [(0, .030 * S), (.25, .035 * S), (.5, .029 * S), (.75, .034 * S), (1, .030 * S)]), ((8, 24), (6, 14), (4, 9), None), chitin(tone=('#8a4614', '#cf8a30'), rim=0, pit=.011, pit_h=.0006, mud=.1), 'Thorax', feat=lambda u, v: dict(edge=.05, growth=np.sin(v * 160) * .8), dens=.7)
dr = []
for x, y, z in ((.225, .22, .70), (-.235, .10, .69), (.10, .455, .705), (-.12, -.135, .70)): dr.append((spike(D(x, y, z), D(x * 1.10, y + .01 * np.sign(y - .15), z - .105), .014 * S, sink=.015, tip_r=.004 * S, power=.3, xs=lambda a, t: 1 + .9 * smooth(.45, .85, t) * smooth(1.05, .9, t)), 'Sac'))
cr.add('Drip', dr[0][0], ((7, skn(dr[0][0], [.2, .45, .65, .8, .92])), (5, skn(dr[0][0], [.4, .85])), None, None), sac_mat(cell=.02, glow=.7), 'Sac', inst=dr, dens=1.0)
L = {'1': ((.20, -.36, .34), (.27, -.40, .35), (.46, -.52, .48), (.62, -.62, .20), (.68, -.70, 0)), '2': ((.20, -.04, .34), (.28, -.04, .35), (.52, -.04, .50), (.72, 0, .20), (.78, .02, 0)), '3': ((.18, .28, .34), (.26, .30, .35), (.48, .44, .48), (.66, .60, .20), (.72, .68, 0))}
M = leg_mats(shell=BLACK)
for i, p in L.items():
    for s, sx in SIDES: leg(cr, s + i, [D(sx * a, b, c) for a, b, c in p], .055 * S, M, thorns=4, kneecap=.80, prof=(1, 1.1, 1))
hairs(cr, 'HairP', pron, np.c_[np.random.default_rng(1).uniform(0, 1, 34), np.random.default_rng(2).uniform(.50, .60, 34)], .055 * S, .004 * S, 'Thorax', mat=horn_mat('#6a4a20', '#d0a860', '#f0dca0', rings=2)); hairs(cr, 'HairT', gas, scatter(30, (.02, .48), (.2, .95), 4), .05 * S, .0036 * S, 'Abd', mat=horn_mat('#6a4a20', '#d0a860', '#f0dca0', rings=2))
if __name__ == '__main__': cr.main()
