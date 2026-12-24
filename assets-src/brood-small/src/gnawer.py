"""Gnawer: the stout worker. A big ochre head under a dark cap, spade jaws, digging forelegs, and a gaster so full of
Grub that its plates float apart on stretched, glowing skin.    python gnawer.py OUT_DIR [-v]"""
from bugkit import *
S = .78; cr = Bug('gnawer', S); D = cr.D
OCHRE = ('#93561f', '#dda552'); BROWN = ('#35170e', '#70361f'); BODY = chitin(tone=BROWN, rim=.016, pit=.012, pit_h=.0007, mud=.25)
_o = chitin(tone=OCHRE, edge=('#b8772c', '#edc888'), rim=.008, pit=.010, pit_h=.0005, mud=.12); _d = chitin(tone=BROWN, rim=.0, pit=.010, pit_h=.0006, mud=.1)
def headm(c):            # a dark cap on the crown fading into the ochre face
    a, b = _o(c), _d(c); w = smooth(.35, .75, np.sin(2 * np.pi * c.u) + .25 * noise(c.P, 12, 2, 3)) * smooth(.74, .60, c.get('t') + .05 * noise(c.P, 16, 3, 3)); return {k: mix(a[k], b[k], w) for k in a}
def hx(a, t):
    up, sd = np.sin(a), np.cos(a); return 1 + .12 * np.exp(-((np.abs(sd) - .8) / .3) ** 2 - ((t - .30) / .16) ** 2) - .10 * np.exp(-((up - 1) / .18) ** 2 - ((t - .15) / .2) ** 2) + .05 * np.exp(-((np.abs(sd) - .6) / .15) ** 2 - ((t - .72) / .12) ** 2) * (up < 0)
hf = tube(cr, 'Head', [D(0, -.18, .45), D(0, -.32, .48), D(0, -.46, .475), D(0, -.59, .43)], [(0, 0), (0, .08 * S), (.10, .165 * S), (.36, .212 * S), (.62, .192 * S), (.84, .138 * S), (.96, .09 * S), (1, .04 * S), (1, 0)], headm, 'Head', rx=1.0, ry=.86, xs=hx,
          lods=((24, 15), (14, 9), (8, 5), (6, 3)), feat=lambda u, t: dict(edge=np.abs(t - .82) * .3 + .004), dens=1.2)
JAW = horn_mat('#4a200d', '#c07a2c', '#1a0c07', rings=10, tip_at=.75); ANT = chitin(tone=BLACKENED, rim=.0, pit=.008, pit_h=.0003, mud=0)
for s, sx in SIDES:
    eye(cr, s, sx, D(sx * .216, -.345, .520), V(.032, .058, .046) * S, -10, socket=chitin(tone=BROWN, rim=0, pit=.008, pit_h=.0004, mud=0))
    # spades: broad flat plates with a toothed inner edge
    b, t = D(sx * .112, -.52, .40), D(sx * .035, -.755, .352); D0 = unit(t - b); inn = 1 if np.cross(D0, V(0, 0, 1))[0] * sx < 0 else -1
    f = spike(b, t, .060 * S, bend=(sx * .16, 0, -.03), flat=.36, sink=.035, tip_r=.022 * S, power=.55, n=12, xs=lambda a, t, i=inn: 1 + .42 * smooth(.05, .5, t) * (1 - .4 * smooth(.8, 1, t)) + .28 * np.exp(-((np.cos(a) * i - 1) / .3) ** 2) * np.abs(np.sin(t * 4.5 * np.pi)) * smooth(.2, .35, t))
    cr.add('Jaw' + s, f, ((10, skn(f, np.linspace(.06, .95, 13))), (7, skn(f, [.25, .5, .75, .95])), (4, skn(f, [.4, .92])), (3, [0, .55, .97, 1])), JAW, f'Mand.{s}', feat=lambda u, v: dict(t=v), dens=1.1)
    feeler(cr, s, [D(sx * .085, -.50, .575), D(sx * .112, -.56, .63), D(sx * .13, -.60, .68)], [D(sx * .13, -.60, .68), D(sx * .175, -.70, .715), D(sx * .22, -.80, .72)], .019 * S, .011 * S, ANT, beads=8)
tube(cr, 'Mouth', [D(0, -.53, .40), D(0, -.60, .385), D(0, -.63, .375)], [(0, 0), (0, .065 * S), (.5, .06 * S), (1, .025 * S), (1, 0)], sac_mat(cell=.02, glow=.5), 'Head', lods=((9, 5), (6, 3), None, None), dens=.7)
def nw(P): h = smooth(-.17 * S, -.26 * S, P[:, 1]); return {'Head': h, 'Thorax': 1 - h}
tube(cr, 'Neck', [D(0, -.12, .455), D(0, -.20, .45), D(0, -.29, .465)], [(0, 0), (0, .095 * S), (.5, .088 * S), (1, .11 * S), (1, 0)], flesh(fold=70, amp=.0018), nw, lods=((12, 6), (8, 3), (5, 2), (4, 2)), dens=.6)
tR = lambda t: S * float(np.interp(t, [0, .1, .3, .48, .56, .75, .92, 1], [.07, .11, .142, .130, .124, .135, .092, .05]))
trunk = rings(cr, 'Trunk', [D(0, -.24, .465), D(0, -.12, .485), D(0, .07, .495), D(0, .235, .465)], tR, 2, plate_mat(BODY, glow=.4, spiracle=.125 * S, n=2, L=.48 * S), 'Thorax', step=.016, tuck=.015, nu=(22, 14, 8, 6), far=(1, 3, 4), l3=3, xs=lambda a, t: 1 - .14 * np.maximum(0, -np.sin(a)) ** 2 + .09 * np.exp(-((np.sin(a) - 1) / .1) ** 2), dens=1.0)
for s, sx in SIDES:
    h = spike(D(sx * .045, .155, .565), D(sx * .105, .30, .70), .030 * S, bend=(0, 0, .16), sink=.03, tip_r=.0015, flare=.012 * S); cr.add('BackSpine' + s, h, ((8, skn(h, [.1, .3, .55, .8])), (5, skn(h, [.4])), (4, [0, .3, 1]), (3, [0, .3, 1])), JAW, 'Thorax', feat=lambda u, v: dict(t=v))
def ww(P): a = smooth(.21 * S, .32 * S, P[:, 1]); return {'Abd': a, 'Thorax': 1 - a}
tube(cr, 'Waist', [D(0, .18, .46), D(0, .26, .470), D(0, .35, .48)], [(0, 0), (0, .05 * S), (.22, .046 * S), (.5, .066 * S), (.75, .05 * S), (1, .06 * S), (1, 0)], chitin(tone=BLACKENED, rim=0, pit=.009, pit_h=.0004, mud=.1), ww, lods=((12, 9), (8, 5), (5, 3), (4, 2)), ry=1.2, dens=.8)
# the swollen gaster: one stretched skin, five shell plates stranded on its back
GP = Path([D(0, .30, .475), D(0, .46, .525), D(0, .70, .565), D(0, .965, .53)]); GR = lambda t: .245 * S * np.maximum(.10, np.sin(np.pi * (.07 + .90 * clamp(t))) ** .62)
n = 5; EC = (np.arange(n) + .5) / n
def gp(t, a, lift=0.0):
    C, Dd, Sd, U = GP.at(t); r = GR(t) * (1 - .10 * np.maximum(0, -np.sin(a)) ** 2) + lift; return C + Sd * (r * np.cos(a))[..., None] + U * (r * .97 * np.sin(a))[..., None]
def sacf(u, v): a = 2 * np.pi * u; t = clamp(v, 0, 1); k = smooth(0, .03, v) * smooth(1, .97, v); C = GP.at(t)[0]; return C + (gp(t, a, .006 * S * np.cos(2 * np.pi * (t * n)) * -1) - C) * k[..., None]
sac = cr.add('Sac', sacf, ((26, 20), (16, 11), (9, 6), (7, 4)), sac_mat(lo='#3c4210', hi='#bccf50', glow=.45), 'Abd', dens=1.0)
team = lambda i: (lambda c: np.full(c.u.shape, 1.0) * (i in (1, 3)) * smooth(.004, .010, c.get('edge') + .002 * noise(c.P, 30, 2, 2)))
for i in range(n):
    def Q(v, t, i=i, up=0.0):
        w = (.80 - .04 * i) / n * np.maximum(1 - np.abs(2 * t - 1) ** 3.5, .02) ** .5; ph = np.pi / 2 + (t - .5) * 2 * np.radians(82 - 7 * abs(i - 1.5)) * (1 - .12 * (2 * v - 1) ** 2); s = EC[i] - w / 2 + w * v + .010 * np.cos(2 * ph)
        P = lambda s_, a_: gp(s_, a_, .010 * S * (1 + .8 * v) + up * S); p = P(s, ph); nn = unit(np.cross(P(s, ph + .01) - P(s, ph - .01), P(s + .004, ph) - P(s - .004, ph))); C = GP.at(s)[0]; return p, nn * np.sign((nn * (p - C)).sum(-1, keepdims=True))
    f = slab(Q, .020 * S, share=.76, edge=.05, edge_s=.10); far2, far3 = (slab(lambda v, t, q=Q, h=h: q(v, t, up=h), k * S, share=.76, edge=.05, edge_s=.10) for h, k in ((.012, .030), (.034, .060)))      # flat facets would sink into the sac: ride higher far off
    wm = .8 / n * GP.length
    def ft(u, v): t = np.where(u <= .76, u / .76, 1 - (u - .76) / .24); return dict(edge=np.minimum(np.minimum(t, 1 - t) * .45 * S, np.minimum(v, 1 - v) * wm), growth=.5 * np.sin(v * 22))
    cr.add(f'Tergite{i}', f, ((slab_us(17, .76, .05, 3), slab_vs(7, .10)), (slab_us(10, .76, .05, 2), [0, .1, .5, .9, 1]), ([0, .2, .38, .56, .76, 1], [0, .15, .85, 1], far2), ([0, .253, .507, .76, 1], [0, .15, .85, 1], far3) if i in (1, 3) else None), chitin(tone=BROWN if i not in (1, 3) else ('#7a441a', '#b87a35'), rim=.012, pit=.012, pit_h=.0007, mud=.05, team=team(i)), 'Abd', feat=ft, dens=1.0)
st = spike(D(0, .94, .535), D(0, 1.06, .49), .045 * S, bend=(0, 0, .1), sink=.03, tip_r=.006); cr.add('Tip', st, ((9, skn(st, [.15, .4, .7, .93])), (6, skn(st, [.4])), (4, [0, .3, 1]), None), JAW, 'Abd', feat=lambda u, v: dict(t=v))
L = {'1': ((.11, -.10, .40), (.17, -.12, .42), (.37, -.24, .58), (.50, -.34, .22), (.55, -.42, 0)), '2': ((.11, .06, .40), (.18, .06, .42), (.41, .04, .60), (.58, .06, .22), (.64, .08, 0)), '3': ((.11, .18, .40), (.17, .20, .42), (.37, .34, .58), (.50, .48, .22), (.55, .56, 0))}
M = leg_mats(shell=('#2c130c', '#66311a'))
for i, p in L.items():
    for s, sx in SIDES:
        P = [D(sx * a, b, c) for a, b, c in p]; fore = i == '1'; leg(cr, s + i, P, (.054 if fore else .045) * S, M, thorns=3, prof=(1.1, 1.3, 1.45) if fore else (1, 1.05, 1.05), kneecap=.82, claws=not fore)
        if fore:
            g = P[4] + V(0, 0, .035 * S); cl = []
            for ang in (-32, 0, 32): d = rz(ang) @ V(sx * .2, -1, 0); cl.append((spike(g + V(0, .02, .01) * S, g + d * .115 * S - V(0, 0, .034 * S), .021 * S, bend=(0, 0, .30), sink=.02, tip_r=.0016, n=6), f'{s}1.tarsus'))
            cr.add('Digger' + s, cl[0][0], ((6, skn(cl[0][0], [.25, .5, .78])), (4, skn(cl[0][0], [.45])), (3, [0, .3, 1]), None), M['claw'], f'{s}1.tarsus', inst=cl, feat=lambda u, v: dict(t=v))
hairs(cr, 'HairT', trunk, scatter(24, (.05, .45), (.08, .92), 2), .05 * S, .004 * S, 'Thorax'); hairs(cr, 'HairH', hf, scatter(26, (.03, .47), (.12, .88), 3), .045 * S, .0036 * S, 'Head'); hairs(cr, 'HairG', sacf, scatter(26, (.04, .46), (.1, .93), 4), .05 * S, .0036 * S, 'Abd')
if __name__ == '__main__': cr.main()
