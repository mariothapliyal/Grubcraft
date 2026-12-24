"""Rib Harpies of the ridges: a hollow rib cage with a dead bird's skull, flying on skin stretched over fingers of
bone. Skeleton and clips borrowed from the Brood Drone-Moths.    python rib_harpy.py OUT_DIR [--size 2048] [--holes]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from titan_parts import *
cr = Creature('rib-harpy', os.environ.get('RIG', '/mnt/project-files/assets-src/grubcraft/brood/moths/moths.glb')); K = .45
W = axis_w(['Head', 'Thorax', 'Abd'], [-.22, .20], .05); BT = ('#5c4a32', '#cbb88f')
BM = scaled(bone(tone=BT, moss=0, crack=1.3, stain=1.7), K); BD = scaled(bone(tone=('#4a3826', '#a48c62'), moss=0, stain=2), K); MU = scaled(muscle(tone=('#2c0f10', '#8a3f34'), amp=.009), .4)
# ---- wet core of the chest, burning low, and the bare gut of the tail
p = Path([V(0, .70, .47), V(0, .52, .50), V(0, .32, .545), V(0, .10, .57), V(0, -.10, .59), V(0, -.22, .62)])
b = sweep(p, [(0, 0), (.02, .015), (.20, .040), (.40, .065), (.55, .095), (.75, .115), (.92, .080), (1, .055), (1, 0)], ry=1.1, xs=lambda a, t: 1 + .08 * np.sin(3 * a + 9 * t)); k = b.kv
def core(c): r = MU(c); y = c.P[..., 1]; g = smooth(.26, .12, y) * smooth(-.18, -.05, y) * clamp(.35 + .8 * noise(c.P, 9, 2, 3)); r['emis'] = (g * .9)[..., None] * srgb(RED); r['col'] = mix(r['col'], srgb('#ff8a4a'), g * .4); return r
cr.add('Core', b, [(16, np.unique(np.r_[k, (k[1:-1] + k[2:]) / 2])), (11, k), (7, k[[0, 2, 4, 5, 6, 8]]), (4, k[[0, 2, 5, 8]])], core, W, feat=lambda u, v: dict(fib=u * 9 + v), dens=1.0)
# ---- rib cage, breastbone, spine
rb = []
for i, y in enumerate((-.13, -.05, .03, .11, .19, .26)):
    r = [.105, .140, .155, .150, .125, .095][i]
    for s, sx in SIDES: rb.append((spike(None, None, .0165, up=(0, 1, 0), sink=.012, tip_r=.006, power=.35, n=9, flat=1.5, pts=[V(0, y, .69 - .01 * i), V(sx * r * .75, y + .012, .675 - .012 * i), V(sx * r, y + .035, .575 - .012 * i), V(sx * r * .72, y + .035, .475 - .004 * i), V(sx * r * .18, y + .012, .435 + .004 * i)]), 'Thorax' if y < .2 else 'Abd'))
horns(cr, 'Ribs', rb, 'Thorax', r=7, lods=(9, 5), far=((3, (.25, .5, .75)), (3, (.5,))), mat=BM, dens=1.4)
kl = spike(None, None, .024, up=(1, 0, 0), sink=.02, tip_r=.006, flat=1.0, power=.5, pts=[V(0, -.17, .53), V(0, -.09, .435), V(0, .08, .405), V(0, .27, .44)]); cr.add('Keel', kl, [(8, skn(kl, np.linspace(.1, .95, 8))), (6, skn(kl, [.3, .6])), (4, skn(kl, [.5])), None], BM, 'Thorax', feat=lambda u, v: dict(t=v))
vb, sp = [], []
for i in range(17):
    y = -.24 + .062 * i; z = np.interp(y, [-.24, -.05, .20, .45, .76], [.655, .700, .665, .575, .475]); q = np.interp(i, [0, 5, 16], [.026, .030, .011]); bn = 'Thorax' if y < .2 else 'Abd'; vb.append((blob(V(0, y, z), (q * 1.25, .030, q), xs=lambda x: 1 + .14 * np.cos(2 * np.arctan2(x[..., 1], x[..., 0]))), bn)); sp.append((spike(V(0, y, z + q * .4), V(0, y + .035, z + q * 3.0), q * .55, up=(1, 0, 0), flat=1.6, sink=.01, tip_r=.003, n=5), bn))
many(cr, 'Spine', vb, [(9, 6), (6, 4), (4, 3), None], BM, 'Thorax', dens=1.2); horns(cr, 'Spurs', sp, 'Thorax', r=6, lods=(3, 1), far=((3, ()), None), mat=BM)
# a tail blade of three spines
horns(cr, 'Tail', [(spike(V(0, .68, .485), V(x, .86, .47 + z), .014, bend=(0, 0, .1), sink=.02, tip_r=.002), 'Abd') for x, z in ((0, .02), (.07, -.01), (-.07, -.01))], 'Abd', r=6, lods=(4, 2), far=((3, ()), None), mat=BD)
# ---- neck and bird's skull
np_ = sweep(Path([V(0, -.12, .63), V(0, -.24, .66), V(0, -.33, .655)]), [(0, 0), (0, .060), (.4, .048), (.8, .052), (1, .045), (1, 0)]); cr.add('Neck', np_, [(12, 6), (8, 4), (5, 2), None], MU, W, feat=lambda u, v: dict(fib=u * 7 + v))
sp_ = Path([V(0, -.27, .655), V(0, -.36, .665), V(0, -.47, .640), V(0, -.60, .600), V(0, -.71, .545), V(0, -.745, .490)])
sk = sweep(sp_, [(0, 0), (0, .050), (.10, .080), (.24, .088), (.36, .068), (.48, .046), (.70, .032), (.90, .015), (1, .003), (1, 0)], rx=1.0, ry=.95, xs=lambda a, t: 1 - .24 * np.exp(-((np.abs(np.cos(a)) - .88) / .18) ** 2 - ((t - .30) / .055) ** 2) + .10 * np.exp(-((np.sin(a) - .55) / .25) ** 2 - ((t - .27) / .08) ** 2)); kk = sk.kv
cr.add('Skull', sk, [(20, np.unique(np.r_[kk, (kk[1:-1] + kk[2:]) / 2])), (13, kk), (8, kk[[0, 1, 3, 5, 6, 8, 9]]), (5, kk[[0, 1, 3, 5, 9]])], scaled(bone(tone=BT, moss=0, crack=1.5, stain=1.8, team=lambda c: smooth(-.29, -.31, c.P[..., 1]) * smooth(-.44, -.42, c.P[..., 1]) * smooth(.45, .7, c.N[..., 2])), K), 'Head', feat=lambda u, v: dict(t=sk.t_of(v), len=.5, fold=smooth(.55, 1, np.exp(-((np.abs(np.cos(2 * np.pi * u)) - .88) / .2) ** 2 - ((sk.t_of(v) - .30) / .05) ** 2))), dens=1.5)
jp = sweep(Path([V(0, -.36, .605), V(0, -.46, .565), V(0, -.58, .525), V(0, -.68, .492)]), [(0, 0), (0, .040), (.3, .034), (.7, .020), (.95, .008), (1, 0)], rx=1.2, ry=.55); cr.add('Beak', jp, [(11, 9), (7, 5), (4, 3), None], BD, 'Head', feat=lambda u, v: dict(t=v), dens=1.2)
te = []
for s, sx in SIDES:
    z = unit(V(sx * .9, -.4, .15)); x = unit(np.cross(V(0, 0, 1), z)); cr.add('Eye' + s, blob(V(sx * .060, -.408, .668), .020, np.stack([x, np.cross(z, x), z], 1)), [(10, 7), (6, 4), (4, 3), None], ember_eye(), 'Head', dens=2.5)
    for j in range(4): y = -.50 - .05 * j; zc = np.interp(-y, [.47, .60, .71], [.640, .600, .545]); te.append(spike(V(sx * (.032 - .005 * j), y, zc - .024), V(sx * (.030 - .005 * j), y - .008, zc - .062), .0075, sink=.008, tip_r=.001, n=4))
    aP = [V(sx * .05, -.34, .72), V(sx * .075, -.33, .79), V(sx * .11, -.30, .85), V(sx * .14, -.24, .91), V(sx * .16, -.17, .93)]; f = spike(None, None, .017, sink=.02, tip_r=.002, pts=aP); cr.add('Crest' + s, f, [(7, skn(f, np.linspace(.1, .9, 7))), (5, skn(f, [.3, .6])), (3, skn(f, [.5])), None], horn_mat('#54402a', '#b89c6c', '#2a1a0f'), 'Head', feat=lambda u, v: dict(t=v))
horns(cr, 'Teeth', te, 'Head', r=5, lods=(2, 0), far=(None, None), mat=BM)
# ---- wings: skin over four long fingers
def skin(tone, team=None):
    def m(c):
        P = c.P; n1 = noise(P, 5, 1, 4); n2 = noise(P, 22, 2, 3); s, t = c.get('s'), c.get('t'); ve = np.maximum(spider(P, 7, .05, 4), spider(P, 16, .05, 2) * .6); f = c.get('finger'); thin = clamp(.5 + .4 * n1 - .5 * f - .3 * ve); fold = np.sin(s * 60 + 5 * n1) * (1 - f)
        col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.15 + .75 * thin + .15 * n2)); col = mix(col, srgb('#2a0c10'), ve * .7); te_ = 0.0
        if team is not None: te_ = smooth(.4, .6, team(c) * (1 - .8 * smooth(.25, .75, noise(P, 9, 2, 3)))); col = mix(col, clamp(.66 + .14 * n1 - .2 * ve)[..., None] * np.ones(3) * .85, te_)
        col = mix(col, srgb('#1a0c0a'), smooth(.90, 1, s + .05 * n2) * .7); return out(c, .0012 * fold + ve * .0016 + .0006 * n2, col, .34 + .12 * n2, 0.0, te_)
    return m
def wing(nm, bn, root, tips, r, tone, cut, team=None, nu=0):
    root = np.array(root, float); T = np.array(tips, float); n = len(T); an = np.linspace(0, 1, n)
    def srf(s, t):          # t: from the leading finger to the last, s: root to edge
        g = np.stack([np.interp(t, an, T[:, i]) for i in range(3)], -1); w = np.abs(np.sin(np.pi * t * (n - 1))); e = 1 - cut * w ** .8 * (1 + .25 * np.sin(t * 23)) ; q = root + (g - root) * (s * e)[..., None]; q[..., 2] += .07 * np.sin(np.pi * np.clip(s * .9, 0, 1)) - .030 * w * s; return q
    def fn(u, v):
        up = u <= .5; t = np.where(up, u * 2, 2 - 2 * u); q = srf(v, t); nn = plate_normal(srf, v, t); nn = nn * np.sign(nn[..., 2:3] + 1e-9); return q + nn * (np.where(up, .0035, -.0035) * np.minimum(1, np.minimum(t, 1 - t) / .02))[..., None]
    fn.share = .5
    a = np.linspace(0, 1, 2 * (n - 1) + 1); U = lambda a: np.r_[a / 2, .5 + a[1:] / 2]; fin = lambda u, v: (lambda t: dict(s=v, t=t, finger=np.exp(-(np.abs(np.sin(np.pi * t * (n - 1))) / .13) ** 2)))(np.where(u <= .5, u * 2, 2 - 2 * u))
    cr.add('Skin' + nm, fn, [(U(np.linspace(0, 1, 4 * (n - 1) + 1)), [0, .1, .25, .42, .60, .78, .90, 1]), (U(a), [0, .15, .4, .7, 1]), (U(np.linspace(0, 1, n)), [0, .3, .7, 1]), (U(np.linspace(0, 1, max(3, n // 2 + 1))), [0, .5, 1])], skin(tone, team), bn, feat=fin, dens=.62)
    fl = []
    for i in range(n): sg = [srf(np.array(x), np.array(an[i])) for x in (0, .2, .4, .6, .8, 1.03)]; fl.append(spike(None, None, r * (1 if i else 1.5), sink=.02, tip_r=r * .18, power=.6, n=8, pts=sg, xs=lambda a, t: 1 + .35 * np.exp(-((t - .42) / .04) ** 2) + .25 * np.exp(-((t - .72) / .03) ** 2)))
    cr.add('Fingers' + nm, fl[0], [(8, skn(fl[0], [.12, .25, .36, .42, .48, .62, .72, .8, .92])), (5, skn(fl[0], [.2, .42, .7])), (3, skn(fl[0], [.42])), (3, skn(fl[0], [])) if nu == 0 else None], BM, bn, inst=[(x, bn) for x in fl], feat=lambda u, v: dict(t=v, len=1.0), dens=1.0)
for s, sx in SIDES:
    m = lambda q: [(sx * a, b_, c) for a, b_, c in q]
    wing('W' + s, 'Wing.' + s, (sx * .10, -.03, .66), m([(1.02, -.62, .74), (1.24, -.20, .73), (1.14, .20, .70), (.80, .42, .67), (.36, .40, .65)]), .020, ('#3a1216', '#a65a4c'), .22, team=lambda c: smooth(.52, .55, c.get('s') + .02 * noise(c.P, 9, 2, 3)) * smooth(.74, .71, c.get('s') + .02 * noise(c.P, 9, 1, 3)))
    wing('H' + s, 'Hind.' + s, (sx * .08, .12, .635), m([(.62, .52, .63), (.50, .70, .61), (.22, .66, .60)]), .011, ('#2e1014', '#8a463c'), .26, nu=1)
LG = {'1': (((.07, -.13, .51), (.10, -.16, .48), (.17, -.28, .32), (.14, -.34, .13), (.13, -.36, .06)), .014), '2': (((.08, .02, .51), (.10, .02, .48), (.21, 0, .32), (.19, -.04, .13), (.19, -.06, 0)), .021), '3': (((.07, .15, .51), (.10, .17, .48), (.19, .27, .32), (.16, .32, .13), (.16, .31, 0)), .019)}
for i, (q, r) in LG.items():
    for s, sx in SIDES: bone_leg(cr, s + i, [V(sx * a, b_, c) for a, b_, c in q], r, BM if i != '1' else BD, MU, claw={'1': .06, '2': .095, '3': .085}[i], fat=1.25, lod3=i == '2')
if __name__ == '__main__': main(cr)
