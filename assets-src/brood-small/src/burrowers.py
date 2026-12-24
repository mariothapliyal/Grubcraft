"""Burrowers: mole-cricket tunnellers. A great plated neck shield, a small pointed head, two broad digging spades with
claw tines, short teal wing-cases and a ringed abdomen with tail spikes.    python burrowers.py OUT_DIR [-v]"""
from bugkit import *
S = .82; cr = Bug('burrowers', S); D = cr.D
BROWN = ('#35170e', '#70361f'); HEAD = chitin(tone=BROWN, rim=.010, pit=.010, pit_h=.0006, mud=.3)
hf = tube(cr, 'Head', [D(0, -.24, .465), D(0, -.36, .475), D(0, -.47, .455), D(0, -.565, .415)], [(0, 0), (0, .06 * S), (.12, .100 * S), (.38, .124 * S), (.62, .106 * S), (.85, .062 * S), (.97, .038 * S), (1, .02 * S), (1, 0)], HEAD, 'Head', rx=1.0, ry=.86,
          xs=lambda a, t: 1 + .08 * np.exp(-((np.abs(np.cos(a)) - .85) / .3) ** 2 - ((t - .3) / .15) ** 2), lods=((22, 14), (13, 8), (8, 5), (5, 3)), feat=lambda u, t: dict(edge=np.abs(t - .74) * .25 + .003), dens=1.2)
JAW = horn_mat('#4a200d', '#c07a2c', '#1a0c07', rings=7, tip_at=.7); ANT = chitin(tone=BLACKENED, rim=.0, pit=.008, pit_h=.0003, mud=0)
for s, sx in SIDES:
    eye(cr, s, sx, D(sx * .100, -.395, .50), V(.034, .062, .042) * S, -18, socket=chitin(tone=BLACKENED, rim=0, pit=.008, pit_h=.0004, mud=0))
    jaw(cr, s, sx, D(sx * .045, -.515, .40), D(sx * .008, -.665, .355), .030 * S, (sx * .34, 0, .04), JAW, teeth=2.8, tooth=.4)
    pp = Path([D(sx * .05, -.52, .40), D(sx * .085, -.57, .35), D(sx * .07, -.61, .30)]); cr.add('Palp' + s, sweep(pp, [(0, 0), (0, .012 * S), (.45, .015 * S), (.5, .009 * S), (.55, .014 * S), (.95, .014 * S), (1, 0)]), ((6, 6), (4, 3), None, None), ANT, 'Head', dens=.8, feat=lambda u, v: dict(edge=.03))
    feeler(cr, s, [D(sx * .045, -.445, .505), D(sx * .072, -.52, .56), D(sx * .10, -.58, .60)], [D(sx * .10, -.58, .60), D(sx * .165, -.72, .64), D(sx * .24, -.84, .66)], .0145 * S, .0075 * S, ANT, beads=11)
tube(cr, 'Mouth', [D(0, -.51, .395), D(0, -.56, .38), D(0, -.59, .37)], [(0, 0), (0, .036 * S), (.5, .036 * S), (1, .016 * S), (1, 0)], flesh(tone=MOUTH, fold=60, amp=.001), 'Head', lods=((8, 4), (5, 2), None, None), dens=.6)
# soft body under the shield
def nw(P): h = smooth(-.24 * S, -.34 * S, P[:, 1]); return {'Head': h, 'Thorax': 1 - h}
tube(cr, 'Chest', [D(0, -.37, .455), D(0, -.22, .445), D(0, 0, .455), D(0, .20, .455), D(0, .36, .455)], [(0, 0), (0, .085 * S), (.18, .115 * S), (.45, .175 * S), (.75, .160 * S), (1, .12 * S), (1, 0)], flesh(fold=36, amp=.003), nw, lods=((18, 10), (11, 6), (7, 4), (5, 2)), rx=1.05, ry=.92, dens=.6)
# the neck shield: velvety, thick-lipped, open below in front and behind
PC = V(0, -.085, .475); PR = V(.222, .275, .185)
PV = np.array([(0, 0), (.15, .002), (.35, .005), (.55, .009), (.72, .012), (.80, .006), (.84, .004), (.92, .010), (.975, .015), (1.0, .010), (1.004, .0), (.985, -.009), (.92, -.014), (.75, -.020)])
_q = np.c_[PV[:, 0] * .30, PV[:, 1]]; PK = np.r_[0, np.cumsum(np.linalg.norm(np.diff(_q, axis=0), axis=1))]; PK = np.r_[PK / PK[-1] * .97, 1]; PF = np.r_[PV[:, 0], .6]; PH = np.r_[PV[:, 1], -.03]
_a = np.arange(0, 360, 5.0); _d = np.abs((_a + 180) % 360 - 180); _r = ndimage.gaussian_filter1d(np.radians(np.interp(_d, [0, 30, 60, 95, 130, 160, 180], [74, 82, 102, 112, 98, 82, 78])), 2, mode='wrap'); _RA = PchipInterpolator(np.r_[_a, 360], np.r_[_r, _r[0]])
def pron(u, v):
    az = 2 * np.pi * u; ra = _RA(np.degrees(np.mod(az, 2 * np.pi))); f = np.interp(v, PK, PF); h = np.interp(v, PK, PH); th = f * ra * (1 + .02 * np.sin(5 * az) * smooth(.4, .8, f)); n = np.stack([np.sin(th) * np.sin(az), -np.sin(th) * np.cos(az), np.cos(th)], -1)
    h = h - .009 * np.exp(-(n[..., 0] / .06) ** 2) * smooth(.95, .7, f) + .012 * np.exp(-((np.abs(n[..., 0]) - .40) / .2) ** 2) * smooth(.9, .5, f); p = PC + n * PR + unit(n / PR) * h[..., None]; k = smooth(.97, 1, v)[..., None]
    return (p * (1 - k) + V(0, -.085, .50) * k) * S
def pf(u, v): f = np.interp(v, PK, PF); o = v < PK[10]; return dict(f=f, front=o * 1.0, edge=np.where(o, np.maximum(1 - f, 0) * .27, .01), growth=np.sin(f * 50) * smooth(.7, .95, f) * .7, dirt=.6 * np.exp(-((f - .82) / .03) ** 2) * o)
_ps = chitin(tone=('#411c10', '#854a20'), rim=.026, pit=.014, pit_h=.0010, mud=.45)
def shield(c):           # team colour as a band along the lip's inner step, lit breathing holes on the flanks
    r = _ps(c); f = c.get('f'); s = np.abs(np.sin(2 * np.pi * c.u)); d = np.minimum.reduce([np.hypot((np.abs(np.mod(c.u, 1) - q) * 1.3), (f - .66) * .25) for q in (.20, .26, .32, .80, .74, .68)]); w = smooth(.012, .007, d) * c.get('front')
    r['col'] = mix(r['col'], srgb('#6d9a35'), w); r['h'] = r['h'] - .002 * w; r['emis'] = r['emis'] + (w * .6)[..., None] * srgb(LIME); return r
cr.add('Pronotum', pron, ((32, PK), (20, PK[[0, 2, 4, 6, 8, 9, 11, 14]]), (11, PK[[0, 2, 4, 8, 10, 14]]), (7, PK[[0, 3, 9, 14]])), shield, 'Thorax', feat=pf, dens=1.1)
# hind chest and ringed abdomen, wing-cases over its front half
def aw(P): a = smooth(.22 * S, .36 * S, P[:, 1]); return {'Abd': a, 'Thorax': 1 - a}
AR = lambda t: .158 * S * np.interp(t, [0, .2, .55, .85, 1], [.80, 1.0, 1.0, .72, .40])
gas = rings(cr, 'Abdomen', [D(0, .20, .45), D(0, .45, .455), D(0, .78, .445), D(0, 1.08, .42)], AR, 8, plate_mat(chitin(tone=BLACKENED, rim=.012, pit=.011, pit_h=.0006, mud=.25, team=bands_of((4, 6), .22)), n=8, L=.88 * S, glow=.35, spiracle=.15 * S), aw, step=.010, tuck=.010, nu=(20, 13, 8, 6), l3=4, ry=.88, dens=1.1)
TEAL = shiny(('#0f2f33', '#2a6a68'), edge=('#8a4a12', '#e0a044'), amt=.6, rim=.012, pit=.012, pit_h=.0005, mud=.1, ribs=furrows)
def lace(c):             # veins of a folded wing under the lacquer
    r = TEAL(c); ve = np.maximum(1 - np.abs(noise(c.P, 15, 2, 2, stretch=(1.6, .5, 1))) / .06, 0) * (1 - c.get('inner')); r['h'] = r['h'] + .0009 * ve; r['col'] = mix(r['col'], srgb('#7fae9a'), ve * .35); return r
for s, sx in SIDES:
    wingcase(cr, 'Wing' + s, sx, .185 * S, .69 * S, lambda v: S * (.452 - .010 * v), .176 * S, .162 * S, lambda v: np.interp(v, [0, .15, .6, .9, 1], [.96, 1.05, 1.04, .96, .88]), 88, lambda v: 6 + 62 * smooth(.62, 1.0, v), .016 * S, lace, 'Abd', dens=1.0,
             lods=((slab_us(14, .76, .05, 3), slab_vs(13, .05)), (slab_us(9, .76, .05, 2), slab_vs(7, .05)), ([0, .3, .74, .76, 1], [0, .06, .5, .8, 1]), ([0, .4, .76, 1], [0, .1, .7, 1])))
    ce = spike(D(sx * .035, 1.02, .425), D(sx * .105, 1.33, .475), .024 * S, bend=(sx * .10, 0, .10), sink=.03, tip_r=.0014); cr.add('Cercus' + s, ce, ((7, skn(ce, [.1, .3, .55, .8])), (5, skn(ce, [.4])), (4, [0, .3, 1]), (3, [0, .3, 1])), horn_mat('#3b1b10', '#a86a2a', '#1a0d08', rings=16), 'Abd', feat=lambda u, v: dict(t=v))
    hairs(cr, 'HairC' + s, ce, scatter(12, (0, 1), (.15, .8), 5), .06 * S, .003 * S, 'Abd', lean=.3)
L = {'2': ((.12, .08, .40), (.19, .08, .42), (.38, .06, .58), (.52, .10, .24), (.56, .13, 0)), '3': ((.11, .24, .40), (.18, .26, .42), (.38, .40, .60), (.52, .56, .24), (.56, .64, 0))}
M = leg_mats(shell=('#2c130c', '#66311a'))
for i, p in L.items():
    for s, sx in SIDES: leg(cr, s + i, [D(sx * a, b, c) for a, b, c in p], (.052 if i == '3' else .045) * S, M, thorns=3, prof=(1.15, 1, 1) if i == '3' else (1, 1, 1), kneecap=.80)
# the digging forelegs: thick arms, then a broad amber spade with four tines
bo = lambda x: np.r_[np.array(x) * .55, 1 - np.array(x[::-1][1:]) * .45]
AMBERD = horn_mat('#5a2a0d', '#d8963c', '#2a120a', rings=9, tip_at=.86)
for s, sx in SIDES:
    P = [D(sx * a, b, c) for a, b, c in ((.14, -.16, .40), (.20, -.20, .42), (.34, -.40, .46), (.36, -.60, .22), (.38, -.72, .02))]; n = s + '1'
    leg(cr, n, P, .078 * S, M, thorns=0, prof=(1.1, 1.1, 1.0), kneecap=.82, claws=False, tarsus=False, far=1.0)
    cc = P[3] * .52 + P[4] * .48; ax = unit(P[4] - P[3]); nrm = unit(np.cross(ax, V(1, 0, 0))); nrm = nrm * np.sign(nrm[1]) * -1; wd = V(1, 0, 0) * sx       # nrm faces forward
    def spade(v, t, cc=cc, ax=ax, nrm=nrm, wd=wd):
        x = (t - .5) * 2; w = .155 * S * np.interp(v, [0, .12, .35, .7, 1], [.42, .62, .95, 1.06, .98]); y = (v - .5) * .27 * S - .035 * S * x * x * smooth(.4, 1, v); return cc + wd * (x * w)[..., None] + ax * y[..., None] + nrm * (-.055 * S * x * x + .014 * S * np.cos(3 * x))[..., None]
    def Qs(v, t, f=spade, nrm=nrm): k = plate_normal(f, v, t); return f(v, t), k * np.sign((k * nrm).sum(-1, keepdims=True))
    bw = lambda X, n=n: {f'{n}.tibia': np.full(len(X), .5), f'{n}.tarsus': np.full(len(X), .5)}
    sf = slab(Qs, lambda v, t: S * (.044 - .014 * v), share=.55, edge=.08, edge_s=.10); sf.sheet = True
    cr.add('Spade' + s, sf, ((bo([0, .01, .04, .08, .22, .36, .5, .64, .78, .92, .96, .99, 1]), slab_vs(10, .10)), (bo([0, .02, .08, .3, .5, .7, .92, .98, 1]), slab_vs(6, .10)), (bo([0, .15, .5, .85, 1]), [0, .1, .6, .9, 1]), (bo([0, .5, 1]), [0, .1, .9, 1])), chitin(tone=('#8a4614', '#cf8a30'), edge=('#d9a049', '#f0cd8a'), rim=.016, pit=.013, pit_h=.0009, mud=.45, wear=1.3), bw, feat=lambda u, v: dict(edge=np.minimum(np.minimum(np.mod(u, .55), np.abs(.55 - u)) * .5, (1 - v) * .25), growth=np.sin(v * 34) * .7, dirt=.35 * smooth(.6, 1, v)), dens=1.0)
    tn = []
    for x in (-.80, -.29, .27, .80):
        b = spade(np.array(.90), np.array(.5 + x / 2)); d = unit(ax + wd * x * .32 + nrm * .32); tn.append((spike(b, b + d * (.185 - .03 * abs(x)) * S, .034 * S, bend=nrm * .16, flat=.7, up=nrm, sink=.045, tip_r=.003, n=8), bw))
    cr.add('Tine' + s, tn[0][0], ((8, skn(tn[0][0], [.12, .3, .5, .7, .88])), (6, skn(tn[0][0], [.3, .7])), (4, [0, .3, 1]), (3, [0, .3, 1])), AMBERD, bw, inst=tn, feat=lambda u, v: dict(t=v), dens=1.0)
hairs(cr, 'HairP', pron, np.c_[np.random.default_rng(1).uniform(0, 1, 60), np.random.default_rng(2).uniform(.06, .42, 60)], .035 * S, .0034 * S, 'Thorax'); hairs(cr, 'HairA', gas, scatter(28, (.02, .48), (.55, .95), 4), .045 * S, .0034 * S, 'Abd')
if __name__ == '__main__': cr.main()
