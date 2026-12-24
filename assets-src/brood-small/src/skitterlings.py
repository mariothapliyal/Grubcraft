"""Skitterlings: army-ant raiders. Chestnut plates with amber lips, lime light in the folds, a gaster banded in
team lacquer, sickle jaws, two back spines and a sting.    python skitterlings.py OUT_DIR [-v]"""
from bugkit import *
S = .80; cr = Bug('skitterlings', S); D = cr.D
HEAD = chitin(tone=('#35170e', '#70361f'), rim=.012, pit=.010, pit_h=.0006, mud=.12); BODY = chitin(tone=('#35170e', '#70361f'), rim=.016, pit=.012, pit_h=.0007, mud=.15)
# head: broad and heart-shaped behind, narrowing to the jaws
def hx(a, t):
    up, sd = np.sin(a), np.cos(a)
    return 1 + .13 * np.exp(-((np.abs(sd) - .85) / .3) ** 2 - ((t - .26) / .14) ** 2) - .16 * np.exp(-((up - 1) / .22) ** 2 - ((t - .12) / .16) ** 2) + .05 * np.exp(-((np.abs(sd) - .35) / .10) ** 2 - ((t - .72) / .14) ** 2) * (up > 0)
hf = tube(cr, 'Head', [D(0, -.24, .54), D(0, -.36, .565), D(0, -.48, .55), D(0, -.605, .505)], [(0, 0), (0, .06 * S), (.10, .125 * S), (.32, .160 * S), (.58, .145 * S), (.82, .105 * S), (.96, .070 * S), (1, .03 * S), (1, 0)], HEAD, 'Head', rx=1.05, ry=.80, xs=hx,
          lods=((24, 15), (16, 10), (8, 5), (5, 3)), feat=lambda u, t: dict(edge=np.abs(t - .80) * .25 + .003, growth=.4 * np.sin(60 * t) * smooth(.6, .9, t)), dens=1.25)
def lab(v, t):
    a = (t - .5) * 2; w = .088 * (1 - .30 * v * v); return S * np.stack([w * np.sin(a) / .84, -.50 - .125 * v + .03 * a * a, .612 - .075 * v - .05 * a * a - .02 * v * v], -1)
def Ql(v, t): n = plate_normal(lab, v, t); return lab(v, t), n * np.sign(n[..., 2:3])
cr.add('Clypeus', slab(Ql, .022 * S, share=.7, edge=.12, edge_s=.12), ((slab_us(8, .7, .12, 2), slab_vs(6, .12)), (slab_us(6, .7, .12, 1), 3), None, None), chitin(tone=('#8a4614', '#cf8a30'), rim=.012, pit=.008, pit_h=.0004, mud=0), 'Head', feat=lambda u, v: dict(edge=(1 - v) * .06))
JAW = horn_mat('#4a200d', '#c07a2c', '#1a0c07', rings=8, tip_at=.7); ANT = chitin(tone=BLACKENED, rim=.0, pit=.008, pit_h=.0003, mud=0)
for s, sx in SIDES:
    eye(cr, s, sx, D(sx * .150, -.405, .592), V(.036, .062, .046) * S, -14, socket=chitin(tone=BLACKENED, rim=0, pit=.008, pit_h=.0004, mud=0))
    jaw(cr, s, sx, D(sx * .078, -.56, .505), D(sx * .012, -.835, .455), .046 * S, (sx * .46, 0, .04), JAW, teeth=4.2, tooth=.42)
    feeler(cr, s, [D(sx * .055, -.535, .605), D(sx * .085, -.60, .72), D(sx * .11, -.64, .82)], [D(sx * .11, -.64, .82), D(sx * .165, -.78, .865), D(sx * .21, -.92, .88)], .0165 * S, .0095 * S, ANT, beads=9)
tube(cr, 'Mouth', [D(0, -.54, .49), D(0, -.60, .47), D(0, -.635, .455)], [(0, 0), (0, .05 * S), (.5, .05 * S), (1, .02 * S), (1, 0)], flesh(tone=MOUTH, fold=60, amp=.0012), 'Head', lods=((9, 5), (6, 3), None, None), dens=.6)
def nw(P): h = smooth(-.24 * S, -.33 * S, P[:, 1]); return {'Head': h, 'Thorax': 1 - h}
tube(cr, 'Neck', [D(0, -.18, .555), D(0, -.27, .54), D(0, -.36, .555)], [(0, 0), (0, .075 * S), (.5, .066 * S), (1, .08 * S), (1, 0)], flesh(fold=70, amp=.0016), nw, lods=((12, 6), (8, 3), (5, 2), (3, 2)), dens=.6)
# trunk: three humped plates, soft between
tp = [D(0, -.315, .565), D(0, -.17, .585), D(0, .03, .600), D(0, .20, .572), D(0, .315, .562)]
tR = lambda t: S * float(np.interp(t, [0, .06, .2, .33, .40, .55, .68, .78, .92, 1], [.05, .085, .128, .118, .108, .128, .108, .104, .085, .045]))
TX = lambda a, t: 1 - .16 * np.maximum(0, -np.sin(a)) ** 2 + .10 * np.exp(-((np.sin(a) - 1) / .10) ** 2)
trunk = rings(cr, 'Trunk', tp, tR, 3, plate_mat(BODY, glow=.5, spiracle=.115 * S, n=3, L=.63 * S), 'Thorax', step=.016, tuck=.014, nu=(22, 14, 8, 6), far=(1, 3, 4), l3=3, ry=1.04, xs=TX, dens=1.0)
for s, sx in SIDES:
    h = spike(D(sx * .045, .235, .640), D(sx * .125, .45, .80), .034 * S, bend=(0, 0, .16), sink=.03, tip_r=.0015, flare=.014 * S)
    cr.add('BackSpine' + s, h, ((8, skn(h, [.1, .3, .55, .8])), (6, skn(h, [.3, .65])), (4, skn(h, [.4])), (3, [0, .3, 1])), JAW, 'Thorax', feat=lambda u, v: dict(t=v))
# waist, then the gaster
def ww(P): a = smooth(.28 * S, .40 * S, P[:, 1]); return {'Abd': a, 'Thorax': 1 - a}
tube(cr, 'Waist', [D(0, .25, .555), D(0, .33, .560), D(0, .42, .592)], [(0, 0), (0, .045 * S), (.22, .042 * S), (.5, .066 * S), (.75, .046 * S), (1, .055 * S), (1, 0)], chitin(tone=BLACKENED, rim=0, pit=.009, pit_h=.0004, mud=.1), ww, lods=((12, 9), (8, 5), (5, 3), (3, 2)), ry=1.25, dens=.8)
gR = lambda t: .212 * S * max(.13, np.sin(np.pi * (.10 + .885 * t ** .92)) ** .62)
gas = rings(cr, 'Gaster', [D(0, .375, .575), D(0, .56, .635), D(0, .80, .672), D(0, 1.0, .665)], gR, 5, plate_mat(chitin(tone=('#35170e', '#70361f'), rim=.018, pit=.013, pit_h=.0007, mud=.08, team=bands_of((1, 3))), glow=.75, spiracle=.19 * S, n=5, L=.65 * S), 'Abd', step=.013, tuck=.015, nu=(26, 18, 9, 6), far=(1, 4), l3=4,
            ry=.95, xs=lambda a, t: 1 - .10 * np.maximum(0, -np.sin(a)) ** 2, dens=1.15)
st = spike(D(0, .975, .662), D(0, 1.13, .60), .030 * S, bend=(0, 0, .12), sink=.03, tip_r=.001); cr.add('Sting', st, ((8, skn(st, [.2, .5, .8])), (6, skn(st, [.4])), (4, [0, .3, 1]), (3, [0, .3, 1])), JAW, 'Abd', feat=lambda u, v: dict(t=v))
# legs
L = {'1': ((.10, -.16, .50), (.16, -.19, .52), (.38, -.36, .72), (.54, -.52, .28), (.60, -.60, 0)), '2': ((.10, .04, .50), (.17, .04, .52), (.42, 0, .74), (.62, .02, .28), (.68, .04, 0)), '3': ((.10, .22, .50), (.16, .24, .52), (.38, .42, .72), (.54, .60, .28), (.60, .70, 0))}
M = leg_mats()
for i, p in L.items():
    for s, sx in SIDES: leg(cr, s + i, [D(sx * a, b, c) for a, b, c in p], .040 * S, M, thorns=3, kneecap=.80)
hairs(cr, 'HairG', gas, scatter(46, (.02, .48), (.1, .93), 1), .055 * S, .0042 * S, 'Abd'); hairs(cr, 'HairT', trunk, scatter(26, (.05, .45), (.08, .92), 2), .05 * S, .004 * S, 'Thorax'); hairs(cr, 'HairH', hf, scatter(22, (.03, .47), (.15, .85), 3), .042 * S, .0036 * S, 'Head')
if __name__ == '__main__': cr.main()
