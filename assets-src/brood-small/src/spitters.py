"""Spitters: slim acid ants with a cold teal sheen. The gaster is a see-through sac of acid held up over the back
in a cage of amber ribs, ending in a nozzle.    python spitters.py OUT_DIR [-v]"""
from bugkit import *
S = .80; cr = Bug('spitters', S); D = cr.D
TONE = ('#1d1411', '#4a2a1c'); HEAD = shiny(TONE, amt=.55, rim=.012, pit=.010, pit_h=.0006, mud=.1); BODY = shiny(TONE, team=bands_of((0, 1), .30, .90), amt=.7, rim=.016, pit=.012, pit_h=.0006, mud=.12)
def hx(a, t):
    up, sd = np.sin(a), np.cos(a); return 1 + .10 * np.exp(-((np.abs(sd) - .85) / .3) ** 2 - ((t - .28) / .15) ** 2) - .10 * np.exp(-((up - 1) / .2) ** 2 - ((t - .12) / .15) ** 2)
hf = tube(cr, 'Head', [D(0, -.24, .56), D(0, -.36, .58), D(0, -.47, .565), D(0, -.585, .52)], [(0, 0), (0, .05 * S), (.12, .095 * S), (.36, .122 * S), (.6, .102 * S), (.84, .062 * S), (.97, .038 * S), (1, .02 * S), (1, 0)], HEAD, 'Head', rx=1.0, ry=.84, xs=hx,
          lods=((22, 15), (13, 9), (8, 5), (5, 3)), feat=lambda u, t: dict(edge=np.abs(t - .78) * .25 + .004), dens=1.25)
JAW = horn_mat('#4a200d', '#c07a2c', '#1a0c07', rings=7, tip_at=.7); ANT = chitin(tone=BLACKENED, rim=.0, pit=.008, pit_h=.0003, mud=0)
for s, sx in SIDES:
    eye(cr, s, sx, D(sx * .100, -.395, .605), V(.036, .068, .044) * S, -18, socket=chitin(tone=BLACKENED, rim=0, pit=.008, pit_h=.0004, mud=0))
    jaw(cr, s, sx, D(sx * .050, -.535, .525), D(sx * .010, -.70, .49), .027 * S, (sx * .36, 0, .04), JAW, teeth=3.2, tooth=.4)
    feeler(cr, s, [D(sx * .045, -.495, .60), D(sx * .078, -.55, .71), D(sx * .10, -.60, .80)], [D(sx * .10, -.60, .80), D(sx * .15, -.72, .845), D(sx * .19, -.84, .86)], .0145 * S, .0085 * S, ANT, beads=9)
tube(cr, 'Mouth', [D(0, -.53, .505), D(0, -.58, .49), D(0, -.61, .48)], [(0, 0), (0, .035 * S), (.5, .036 * S), (1, .016 * S), (1, 0)], flesh(tone=MOUTH, fold=60, amp=.001), 'Head', lods=((8, 4), (5, 2), None, None), dens=.6)
def nw(P): h = smooth(-.24 * S, -.33 * S, P[:, 1]); return {'Head': h, 'Thorax': 1 - h}
tube(cr, 'Neck', [D(0, -.18, .575), D(0, -.27, .56), D(0, -.36, .57)], [(0, 0), (0, .066 * S), (.5, .056 * S), (1, .068 * S), (1, 0)], flesh(fold=70, amp=.0016), nw, lods=((12, 6), (8, 3), (5, 2), (3, 2)), dens=.6)
tp = [D(0, -.305, .585), D(0, -.17, .60), D(0, .02, .618), D(0, .19, .598), D(0, .31, .588)]
tR = lambda t: S * float(np.interp(t, [0, .06, .2, .33, .40, .55, .68, .78, .92, 1], [.045, .072, .110, .100, .092, .110, .092, .090, .074, .042]))
trunk = rings(cr, 'Trunk', tp, tR, 3, plate_mat(BODY, glow=.45, spiracle=.10 * S, n=3, L=.62 * S), 'Thorax', step=.014, tuck=.013, nu=(20, 13, 8, 6), far=(1, 3, 4), l3=3, ry=1.04, xs=lambda a, t: 1 - .16 * np.maximum(0, -np.sin(a)) ** 2 + .12 * np.exp(-((np.sin(a) - 1) / .08) ** 2), dens=1.0)
# waist and the stalk that lifts the sac
def ww(P): a = smooth(.30 * S, .40 * S, P[:, 1] + .3 * (P[:, 2] - .6 * S)); return {'Abd': a, 'Thorax': 1 - a}
tube(cr, 'Stalk', [D(0, .25, .58), D(0, .335, .605), D(0, .385, .70), D(0, .40, .85)], [(0, 0), (0, .044 * S), (.14, .042 * S), (.27, .064 * S), (.38, .046 * S), (.55, .066 * S), (.66, .056 * S), (.85, .082 * S), (1, .09 * S), (1, 0)], shiny(BLACKENED, rim=0, pit=.009, pit_h=.0004, mud=.05), ww, lods=((14, 14), (9, 8), (6, 5), (4, 3)), up=(0, 1, .2), dens=.9)
# the sac, its cage and nozzle: Abd carries the lower part, Abd2 curls the rest forward
bz = lambda P: smooth(.85 * S, .95 * S, P[:, 2])
def sw(P): b = bz(P); return {'Abd': 1 - b, 'Abd2': b}
SP = [D(0, .425, .80), D(0, .31, .915), D(0, .20, 1.005), D(0, .07, 1.085)]; sr = [(0, 0), (0, .06 * S), (.06, .13 * S), (.22, .235 * S), (.46, .275 * S), (.70, .235 * S), (.90, .135 * S), (1, .06 * S), (1, 0)]
RIB = 6
def sx_(a, t): return 1 + .035 * np.abs(np.cos(RIB * a / 2 + np.pi / 2)) ** .7 + .012 * np.sin(t * 40)
sac = tube(cr, 'Sac', SP, sr, sac_mat(glow=.42), sw, lods=((30, 17), (18, 10), (10, 6), (7, 4)), xs=sx_, dens=1.05, up=(0, 1, 1))
AMB = horn_mat('#5a2a0d', '#d8963c', '#7a3e14', rings=14, tip_at=.95); it = []
for k in range(RIB):
    u = (k + 0.0) / RIB; v = np.linspace(.035, .965, 13); P = sac(np.full(13, u), v); c = Path(SP); Q = sac(np.full(13, (u + .5) % 1), v); o = unit(P - Q); pts = P + o * .004 * S; i0 = pts[0] - o[0] * .03; i1 = pts[-1] - o[-1] * .03
    f = sweep(Path(np.r_[i0[None], pts, i1[None]], up=o[6]), [(0, 0), (0, .010 * S), (.15, .017 * S), (.5, .014 * S), (.85, .017 * S), (1, .010 * S), (1, 0)], ry=1.25); it.append((f, sw))
cr.add('Rib', it[0][0], ((6, np.r_[0, np.linspace(.03, .97, 12), 1]), (4, np.r_[0, np.linspace(.05, .95, 7), 1]), (3, [0, .08, .3, .5, .7, .92, 1]), None), AMB, sw, inst=it, feat=lambda u, v: dict(t=v), dens=.9)
nz = sweep(Path([D(0, .12, 1.055), D(0, .02, 1.07), D(0, -.07, 1.02)]), [(0, 0), (0, .085 * S), (.15, .088 * S), (.22, .070 * S), (.42, .058 * S), (.5, .064 * S), (.56, .050 * S), (.85, .036 * S), (.96, .044 * S), (1, .040 * S), (.99, .026 * S), (.88, .018 * S), (.8, 0)])
cr.add('Nozzle', nz, ((12, nz.kv), (8, nz.kv[[0, 1, 3, 5, 7, 9, 11, 12]]), (6, nz.kv[[0, 1, 4, 9, 12]]), (4, nz.kv[[0, 1, 9, 12]])), horn_mat('#5a2a0d', '#d8963c', '#3a1a0a', rings=9, tip_at=.8), 'Abd2', feat=lambda u, v: dict(t=v))
drop = blob(D(0, -.075, .995), V(.022, .022, .034) * S); cr.add('Drop', drop, ((8, 6), (5, 4), None, None), sac_mat(cell=.012, glow=.8), 'Abd2')
L = {'1': ((.09, -.16, .52), (.15, -.19, .54), (.36, -.38, .66), (.52, -.54, .26), (.58, -.62, 0)), '2': ((.09, .04, .52), (.16, .04, .54), (.40, 0, .68), (.60, .02, .26), (.66, .04, 0)), '3': ((.09, .22, .52), (.15, .24, .54), (.36, .42, .66), (.52, .60, .26), (.58, .70, 0))}
M = leg_mats(); M['seg'] = shiny(BLACKENED, amt=.4, rim=.013, pit=.011, pit_h=.0006, mud=.25, grain=(1, 1, .4)); M['far'] = M['seg']; M['amb'] = shiny(('#1c3a3a', '#3f7f78'), edge=('#8fc9b8', '#d8f0dc'), amt=.8, rim=.010, pit=.010, pit_h=.0004, mud=.1)
for i, p in L.items():
    for s, sx in SIDES: leg(cr, s + i, [D(sx * a, b, c) for a, b, c in p], .038 * S, M, thorns=2, kneecap=.80)
hairs(cr, 'HairT', trunk, scatter(24, (.05, .45), (.08, .92), 2), .045 * S, .0036 * S, 'Thorax'); hairs(cr, 'HairH', hf, scatter(20, (.03, .47), (.15, .85), 3), .038 * S, .0033 * S, 'Head')
if __name__ == '__main__': cr.main()
