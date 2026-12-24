"""Spawnlings: plump larva-ants. A round amber head, soft cream body, ringed belly with one team band and light under the
skin, stubby soft legs.    python spawnlings.py OUT_DIR [-v]"""
from bugkit import *
S = .62; cr = Bug('spawnlings', S); D = cr.D
HEAD = chitin(tone=('#b06a25', '#e8b863'), edge=('#c98a3a', '#f3d9a0'), rim=.006, pit=.009, pit_h=.0004, mud=.05, wear=.4); SK = grubskin(fold=34)
def hx(a, t): up, sd = np.sin(a), np.cos(a); return 1 + .07 * np.exp(-((np.abs(sd) - .8) / .3) ** 2 - ((t - .32) / .18) ** 2) - .07 * np.exp(-((up - 1) / .14) ** 2 - ((t - .25) / .3) ** 2)
hf = tube(cr, 'Head', [D(0, -.17, .405), D(0, -.30, .43), D(0, -.44, .42), D(0, -.565, .37)], [(0, 0), (0, .08 * S), (.10, .148 * S), (.38, .194 * S), (.64, .178 * S), (.85, .125 * S), (.96, .08 * S), (1, .04 * S), (1, 0)], HEAD, 'Head', rx=1.0, ry=.90, xs=hx, lods=((24, 15), (14, 9), (8, 5), (5, 3)), feat=lambda u, t: dict(edge=np.abs(t - .80) * .3 + .003), dens=1.2)
JAW = horn_mat('#6a3412', '#d08f3f', '#2a130a', rings=6, tip_at=.75); ANT = grubskin(tone=('#8a5a34', '#d9b27c'), fold=10, amp=.0004)
for s, sx in SIDES:
    eye(cr, s, sx, D(sx * .182, -.380, .468), V(.048, .078, .060) * S, -18, socket=chitin(tone=('#7a4218', '#b87732'), rim=0, pit=.008, pit_h=.0003, mud=0), lid=.16)
    jaw(cr, s, sx, D(sx * .078, -.495, .345), D(sx * .012, -.735, .29), .046 * S, (sx * .44, 0, .03), JAW, teeth=3.2, tooth=.34)
    feeler(cr, s, [D(sx * .065, -.45, .555), D(sx * .092, -.50, .59), D(sx * .11, -.54, .62)], [D(sx * .11, -.54, .62), D(sx * .15, -.62, .655), D(sx * .18, -.70, .66)], .0185 * S, .011 * S, ANT, beads=7)
tube(cr, 'Mouth', [D(0, -.50, .345), D(0, -.565, .33), D(0, -.60, .32)], [(0, 0), (0, .05 * S), (.5, .05 * S), (1, .02 * S), (1, 0)], flesh(tone=MOUTH, fold=60, amp=.001), 'Head', lods=((9, 5), (6, 3), None, None), dens=.6)
def nw(P): h = smooth(-.17 * S, -.26 * S, P[:, 1]); return {'Head': h, 'Thorax': 1 - h}
tube(cr, 'Neck', [D(0, -.12, .40), D(0, -.20, .40), D(0, -.28, .42)], [(0, 0), (0, .10 * S), (.5, .09 * S), (1, .11 * S), (1, 0)], grubskin(fold=60, amp=.0022, tone=('#a77562', '#e6c7a4')), nw, lods=((12, 6), (8, 3), (5, 2), (4, 2)), dens=.7)
def soft(cr, name, pts, R, n, mat, w, bulge, nu, na, lods, feat=None, dens=1.0, flat=.10):
    """Fat soft rings with deep creases, one skin."""
    p = Path(pts)
    def fn(u, v):
        a = 2 * np.pi * u; t = clamp(v); C, Dd, Sd, U = p.at(t); f = np.mod(t * n, 1.0); w_ = np.sin(np.pi * f) ** .45; r = R(t) * (1 - bulge + bulge * w_) * (1 - flat * np.maximum(0, -np.sin(a)) ** 2) * smooth(-.012, .03, v) * smooth(1.012, .97, v) * (1 + .02 * np.sin(3 * a + 5 * np.floor(t * n)))
        r = r * ((v > 0) & (v < 1)); return C + Sd * (r * np.cos(a))[..., None] + U * (r * np.sin(a))[..., None]
    fn.path = p; cr.add(name, fn, lods, mat, w, feat=lambda u, v: {**dict(t=v, i=clamp(np.floor(v * n), 0, n - 1), f=np.mod(v * n, 1.0), len=p.length, crease=1 - np.sin(np.pi * np.mod(v * n, 1.0)) ** .4, belly=smooth(-.35, -.75, np.sin(2 * np.pi * u)), dirt=.5 * (1 - np.sin(np.pi * np.mod(v * n, 1.0)) ** .3)), **(feat(u, v) if feat else {})}, dens=dens); return fn
def belly(c):
    r = SK(c); P = c.P; cr_ = c.get('crease'); n1 = noise(P, 7, 1, 3); ga = clamp(.55 + .6 * n1) * smooth(.75, .1, np.abs(np.sin(2 * np.pi * c.u) + .1)) * (1 - cr_)      # light low on the flanks, under the skin
    ve = np.maximum(1 - np.abs(noise(P, 10, 4, 3)) / .06, 0); r['col'] = mix(r['col'], srgb('#7c4258'), cr_ * .75); r['col'] = mix(r['col'], srgb('#b9cf6a'), ga * .5); r['emis'] = (ga * (.16 + .5 * ve))[..., None] * srgb(LIME)
    i = c.get('i'); f = c.get('f') + .05 * noise(P, 26, 3, 3); T = (i == 3) * smooth(.10, .2, f) * smooth(.92, .82, f) * (1 - .8 * c.get('belly')); worn = smooth(.45, .75, noise(P, 26, 2, 3) + .1); T = T * (1 - .8 * worn)
    r['col'] = mix(r['col'], (clamp(.78 + .1 * n1) - .3 * cr_)[..., None] * np.ones(3), T); r['team'] = T; r['emis'] = r['emis'] * (1 - T)[..., None]; return r
kn = lambda n, loc: np.unique(np.round(np.r_[0, .012, [(k + x) / n for k in range(n) for x in loc], .988, 1], 4))
trunk = soft(cr, 'Trunk', [D(0, -.25, .405), D(0, -.10, .405), D(0, .10, .405), D(0, .275, .395)], lambda t: S * np.interp(t, [0, .15, .5, .85, 1], [.105, .130, .132, .118, .085]), 3, SK, 'Thorax', .22, 0, 0, ((20, kn(3, (.05, .25, .5, .75))), (13, kn(3, (.02, .5))), (8, [0, .02, .17, .34, .5, .67, .84, .98, 1]), (6, [0, .03, .5, .97, 1])))
def Qc(v, t): 
    y = -.215 + .13 * v; a = np.radians(8 + 164 * t); R = .140 + .010 * v - .03 * (1 - v) ** 3; n = np.stack([np.cos(a), 0 * a - .1, np.sin(a)], -1); return S * np.stack([R * np.cos(a), y, .405 + R * np.sin(a)], -1), unit(n)
cr.add('Collar', slab(Qc, .024 * S, share=.74, edge=.06, edge_s=.12), ((slab_us(14, .74, .06, 3), slab_vs(6, .12)), (slab_us(9, .74, .06, 2), 3), None, None), chitin(tone=('#8a4614', '#cf8a30'), edge=('#d9a049', '#f0cd8a'), rim=.012, pit=.009, pit_h=.0004, mud=.05), 'Thorax', feat=lambda u, v: dict(edge=np.minimum(v, 1 - v) * .13 * S))
def bw(P): a = smooth(.17 * S, .29 * S, P[:, 1]); return {'Abd': a, 'Thorax': 1 - a}
bel = soft(cr, 'Belly', [D(0, .20, .39), D(0, .40, .40), D(0, .70, .425), D(0, 1.0, .395)], lambda t: .212 * S * np.maximum(.2, np.sin(np.pi * (.07 + .85 * t)) ** .60), 7, belly, bw, .17, 0, 0, ((24, kn(7, (.04, .25, .5, .75))), (15, kn(7, (.0, .5))), (9, [0, .012, .07, .21, .36, .43, .57, .64, .78, .93, 1]), (7, [0, .03, .22, .43, .57, .8, 1])), dens=1.1)
L = {'1': ((.10, -.12, .32), (.15, -.14, .33), (.28, -.22, .42), (.38, -.30, .17), (.42, -.35, 0)), '2': ((.10, .04, .32), (.16, .04, .33), (.32, .03, .43), (.45, .05, .17), (.49, .06, 0)), '3': ((.10, .18, .32), (.15, .20, .33), (.28, .32, .42), (.38, .44, .17), (.42, .50, 0))}
SKL = grubskin(tone=('#94663f', '#e3c493'), fold=44, amp=.0016, veins=.2); M = leg_mats(); M['skin'] = SKL; M['far'] = SKL
for i, p in L.items():
    for s, sx in SIDES: leg(cr, s + i, [D(sx * a, b, c) for a, b, c in p], .052 * S, M, thorns=0, smooth_leg=True, kneecap=.62, far=.95)
hairs(cr, 'HairB', bel, scatter(44, (.02, .48), (.06, .95), 1), .05 * S, .0036 * S, 'Abd', mat=horn_mat('#8a5a2c', '#d9b070', '#f0ddb0', rings=2)); hairs(cr, 'HairH', hf, scatter(20, (.03, .47), (.15, .85), 3), .04 * S, .0036 * S, 'Head', mat=horn_mat('#8a5a2c', '#d9b070', '#f0ddb0', rings=2))
if __name__ == '__main__': cr.main()
