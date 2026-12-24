"""Marrow Golems, the heavy Titan-spawn of the Marrow veins (and the beast the hired Tamers drive): a walking heap
of fused bone, its marrow still warm in the breaks. Skeleton and clips borrowed from the Brood Shellbacks.
    python marrow_golem.py OUT_DIR [--size 2048] [--holes]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from titan_parts import *
cr = Creature('marrow-golem', os.environ.get('RIG', '/mnt/project-files/assets-src/grubcraft/brood/shellbacks/shellbacks.glb')); rg = np.random.default_rng(8); K = .62; HOT = '#ff8a4a'
W = axis_w(['Head', 'Thorax', 'Abd'], [-.34, .40], .08)
BT = ('#5a4a34', '#cdba92'); BM = scaled(bone(tone=BT, moss=.25, crack=1.4, stain=1.7), K); BD = scaled(bone(tone=('#4a3b29', '#ae9a72'), moss=.3, crack=1.4, stain=1.8), K); MU = scaled(muscle(tone=('#2c0f10', '#8a3f34'), amp=.011, fat=.3), .6)
def marrow(c):       # wet, clotted, lit from within
    P = c.P; n1 = noise(P, 6, 1, 3); d, i = cells(P, .035, 5); g = 1 - smooth(0, .02, d[..., 0]); col = mix(srgb('#7a2a20'), srgb('#e8a888'), clamp(.35 + .5 * g + .3 * n1)); return out(c, .006 * g + .003 * n1, col, .16 + .1 * clamp(n1), emis=(.55 * clamp(.35 + .5 * g + .4 * n1) ** 1.5)[..., None] * srgb(HOT))
# ---- the heap itself: marrow and muscle, mostly hidden
p = Path([V(0, .84, .40), V(0, .55, .50), V(0, .15, .56), V(0, -.22, .52), V(0, -.42, .46)])
b = sweep(p, [(0, 0), (0, .12), (.10, .26), (.35, .37), (.62, .39), (.85, .29), (1, .17), (1, 0)], rx=1.08, ry=.88, xs=lambda a, t: 1 + .05 * np.sin(4 * a + 6 * t) + .04 * np.sin(7 * a - 11 * t)); k = b.kv
def heap(c): a, m_ = MU(c), marrow(c); w = smooth(.25, .5, noise(c.P, 3.4, 2, 3) + .1); return {k_: mix(a[k_], m_[k_], w) for k_ in a}
cr.add('Heap', b, [(28, np.unique(np.r_[k, np.linspace(k[2], k[-2], 13)])), (17, np.unique(np.r_[k, .5])), (10, k[[0, 2, 3, 4, 5, 7]]), (6, k[[0, 2, 4, 5, 7]])], heap, W, feat=lambda u, v: dict(fib=u * 14 + v * 2), dens=.8)
# ---- fused plates: shoulder blades, pelvis, ribs, a brow
def plate(c, n, up, w, h, bow, sd, name, bone_, mat, lods=0, th=.055):
    c, n = np.array(c, float), unit(np.array(n, float)); x = unit(np.cross(np.array(up, float), n)); y = np.cross(n, x)
    def P_(s, t):
        a, e = 2 * t - 1, 2 * s - 1; r = (1 - .30 * e ** 2 - .10 * np.sin(3 * a + sd)) ; q = (1 - .28 * a ** 2 + .07 * np.sin(5 * a + sd)); X = a * w * r; Y = e * h * q; return c + x * X[..., None] + y * Y[..., None] + n * (-bow * (a ** 2 * 1.0 + e ** 2 * .8) + .10 * w * np.exp(-((a - .15 * np.sin(sd)) / .16) ** 2) * (1 - e ** 2) + .012 * np.sin(5 * e + sd))[..., None]
    sg = np.sign(plate_normal(P_, np.array(.5), np.array(.5)) @ n)
    def Q(s, t): return P_(s, t), plate_normal(P_, s, t) * sg
    ft = lambda u, v: (lambda t: dict(t=v, len=2 * h, x=2 * t - 1, s=v, inner=(u > .72) * 1.0, broke=.7 * (np.minimum(np.minimum(t, 1 - t), np.minimum(v, 1 - v)) < .03)))(np.where(u <= .72, u / .72, 1 - (u - .72) / .28))
    cr.add(name, slab(Q, th, share=.72, edge=.06, edge_s=.06), [(slab_us(13, .72, .06, 5), slab_vs(10, .06)), (slab_us(9, .72, .06, 3), [0, .06, .35, .65, .94, 1]), ([0, .24, .48, .72, .8133, .9067, 1], [.03, .5, .97]), ([0, .36, .72, .86, 1], [.05, .95])], mat, bone_, feat=ft, dens=1.0)
def painted(f): return scaled(bone(tone=BT, moss=.2, crack=1.4, stain=1.7, team=f), K)
band = painted(lambda c: smooth(.34, .38, c.get('s') + .02 * noise(c.P, 9, 2, 3)) * smooth(.66, .62, c.get('s') + .02 * noise(c.P, 9, 1, 3)) * (1 - c.get('inner')))
for s, sx in SIDES:
    plate((sx * .37, -.10, .70), (sx * .75, -.18, .62), (0, -.35, 1), .25, .27, .11, 1 + sx, 'Blade' + s, 'Thorax', band); plate((sx * .36, .52, .62), (sx * .80, .30, .55), (0, .3, 1), .24, .24, .10, 3 + sx, 'Hip' + s, 'Abd', BM)
    plate((sx * .40, .21, .60), (sx * 1, .05, .35), (0, 0, 1), .17, .24, .08, 5 + sx, 'Flank' + s, 'Thorax', BD)
plate((0, .30, .905), (0, .10, 1), (0, 1, 0), .24, .24, .10, .3, 'Keel', 'Thorax', BM); plate((0, .68, .74), (0, .55, .85), (0, 1, -.4), .23, .19, .09, 2.2, 'Rump', 'Abd', BD); plate((0, -.10, .885), (0, -.35, 1), (0, 1, .2), .22, .20, .09, 4.4, 'Nape', 'Thorax', BM)
# ---- ribs bursting out of the flanks
rb = []
for s, sx in SIDES:
    for i, y in enumerate((-.02, .12, .27, .40)): rb.append((spike(None, None, .040, up=(0, 1, 0), sink=.05, tip_r=.007, power=.5, n=8, flat=.65, pts=[V(sx * .28, y, .48), V(sx * .46, y + .02, .44), V(sx * .52, y + .03, .31), V(sx * .42, y + .02, .18), V(sx * .27, y - .02, .12)]), 'Thorax'))
horns(cr, 'Ribs', rb, 'Thorax', r=8, lods=(8, 4), far=((4, (.3, .7)), None), mat=BD)
# ---- broken shafts on the back, marrow standing in them
sh, mc = [], []
for i, (x, y, z, dx, dy, l, r) in enumerate(((0, .14, .86, .05, .05, .26, .085), (-.17, .32, .82, -.12, .10, .24, .070), (.18, .36, .80, .14, .14, .22, .075), (.13, -.02, .82, .12, -.05, .19, .058), (-.14, .03, .84, -.14, -.02, .17, .052), (.02, .52, .78, .02, .20, .20, .062))):
    a = V(x, y, z - .10); e = a + V(dx, dy, l + .02); f = torn(Path([a, (a + e) / 2 + V(dx * .1, 0, 0), e], up=(0, 1, 0)), r * 1.15, r * 1.05, depth=.07, wall=.30, rag=r * .45, seed=i * 2.3, xs=lambda q, t, i=i: 1 + .08 * np.cos(2 * q + i) + .04 * np.sin(5 * q)); sh.append((f, 'Spines')); d = unit(e - a)
    mc.append((blob(e - d * .035, (r * .72, r * .72, r * .62), xs=lambda q, i=i: 1 + .10 * np.sin(6 * q[..., 0] + i) * np.sin(5 * q[..., 1])), 'Spines'))
for i, (f0, _) in enumerate(sh): cr.add(f'Shaft{i}', f0, [(14, f0.kv), (9, np.delete(f0.kv, [6, 8])), (6, f0.kv[[0, 1, 3, 5, 7, 10, 11]]), (4, f0.kv[[0, 1, 5, 7, 11]]) if i < 2 else None], BM, 'Spines', feat=lambda u, v, f0=f0: dict(t=f0.t_of(v) * .8, len=.3, broke=smooth(f0.lip[0], f0.lip[1], v)), dens=1.1)
cr.add('Cores', mc[0][0], [(12, 7), (8, 5), (5, 3), None], marrow, 'Spines', inst=mc, dens=1.4)
# ---- the head: a blunt, heavy skull with a hanging jaw
sp_ = Path([V(0, -.24, .50), V(0, -.42, .50), V(0, -.60, .46), V(0, -.78, .39), V(0, -.86, .36)])
sk = sweep(sp_, [(0, 0), (0, .15), (.18, .185), (.38, .195), (.55, .165), (.72, .130), (.90, .115), (.98, .085), (1.0, 0)], rx=1.08, ry=.82, xs=lambda a, t: 1 - .20 * np.exp(-((np.abs(np.cos(a)) - .80) / .20) ** 2 - ((t - .56) / .08) ** 2) * (np.sin(a) > 0) + .16 * np.exp(-((np.abs(np.cos(a)) - .72) / .22) ** 2 - ((t - .40) / .08) ** 2) * (np.sin(a) > 0) - .12 * np.exp(-((np.sin(a) - 1) / .12) ** 2) * smooth(.5, .7, t)); kk = sk.kv
cr.add('Skull', sk, [(28, np.unique(np.r_[kk, (kk[1:-1] + kk[2:]) / 2, (kk[3:6] * .75 + kk[4:7] * .25)])), (17, kk), (10, kk[[0, 1, 3, 4, 6, 7, 8]]), (6, kk[[0, 1, 3, 6, 8]])], painted(lambda c: smooth(.10, .05, np.abs(c.P[..., 0])) * smooth(-.36, -.40, c.P[..., 1]) * smooth(-.70, -.66, c.P[..., 1]) * smooth(.2, .5, c.N[..., 2])), 'Head', feat=lambda u, v: dict(t=sk.t_of(v), len=.6, fold=smooth(.45, 1, np.exp(-((np.abs(np.cos(2 * np.pi * u)) - .80) / .16) ** 2 - ((sk.t_of(v) - .56) / .06) ** 2) * (np.sin(2 * np.pi * u) > 0))), dens=1.35)
te = []
for s, sx in SIDES:
    z = unit(V(sx * .75, -.62, .22)); x = unit(np.cross(V(0, 0, 1), z)); cr.add('Eye' + s, blob(V(sx * .138, -.575, .520), .036, np.stack([x, np.cross(z, x), z], 1)), [(12, 8), (8, 5), (5, 3), None], ember_eye(HOT), 'Head', dens=2)
    # each half of the jaw swings on its own bone
    jp = Path([V(sx * .165, -.36, .36), V(sx * .165, -.52, .28), V(sx * .135, -.70, .265), V(sx * .055, -.84, .285)]); jf = sweep(jp, [(0, 0), (0, .055), (.12, .070), (.4, .055), (.75, .048), (.95, .040), (1, 0)], rx=.75, ry=1.1); cr.add('Jaw' + s, jf, [(12, np.unique(np.r_[jf.kv, (jf.kv[1:-1] + jf.kv[2:]) / 2])), (8, jf.kv), (5, jf.kv[[0, 1, 3, 5, 6]]), (3, jf.kv[[0, 1, 4, 6]])], BD, f'Mand.{s}', feat=lambda u, v: dict(t=jf.t_of(v), len=.6))
    for j, t in enumerate((.42, .58, .74, .90)): q = np.asarray(jp.at(np.array(t))[0]); te.append((spike(q + V(0, 0, .03), q + V(-sx * .01, -.01, .105 + (.05 if j == 3 else 0)), .022, sink=.02, tip_r=.004, n=5), f'Mand.{s}'))
    for j, t in enumerate((.66, .77, .88)): te.append((spike(V(sx * (.125 - .02 * j), -.24 - .62 * t, .37 - .02 * j), V(sx * (.125 - .02 * j), -.25 - .62 * t, .295 - .02 * j), .020, sink=.03, tip_r=.004, n=5), 'Head'))
    h = spike(None, None, .062, up=(0, 0, 1), sink=.05, flare=.02, tip_r=.006, n=10, pts=[V(sx * .15, -.40, .60), V(sx * .30, -.46, .69), V(sx * .37, -.62, .72), V(sx * .33, -.78, .66)]); cr.add('Horn' + s, h, [(11, skn(h, np.linspace(.05, .95, 10))), (7, skn(h, [.2, .45, .7])), (4, skn(h, [.35, .7])), (3, skn(h, [.5]))], horn_mat('#54402a', '#b89c6c', '#2a1a0f', rings=16), 'Head', feat=lambda u, v: dict(t=v), dens=1.1)
horns(cr, 'Teeth', te, 'Head', r=6, lods=(4, 1), far=((3, ()), None), mat=scaled(bone(tone=('#5a4326', '#d9c79a'), moss=0, stain=2), .4))
# ---- stone taken up as it rose
for i, (x, y, z, s_, bn) in enumerate(((.26, .16, .82, .11, 'Thorax'), (-.30, .44, .76, .12, 'Abd'), (-.27, .12, .84, .09, 'Thorax'), (.22, .66, .66, .10, 'Abd'))): cr.add(f'Rock{i}', rock((x, y, z), (s_, s_ * .85, s_ * .7), 40 + i, rz(i * 50), rough=.3, facets=12), [(13, 8), (9, 5), (5, 3), None], scaled(stone(size=.11, moss=.6), .6), bn)
# ---- four pillars and two dragging arms
LG = {'1': (((.27, -.11, .40), (.34, -.13, .46), (.60, -.18, .44), (.70, -.22, .17), (.72, -.25, 0)), .078), '2': (((.28, .17, .36), (.36, .17, .38), (.63, .13, .38), (.76, .15, .15), (.78, .15, 0)), .050), '3': (((.27, .44, .40), (.34, .46, .46), (.59, .49, .44), (.70, .55, .17), (.71, .57, 0)), .078)}
for i, (q, r) in LG.items():
    for s, sx in SIDES:
        P5 = [V(sx * a, b_, c) for a, b_, c in q]; bone_leg(cr, s + i, P5, r, BM if i != '2' else BD, MU, claw=.12 if i != '2' else .09, toes=(-38, 0, 38), fat=1.2, k=1.5, lod3=i != '2')
        if i != '2': cr.add('Cuff' + s + i, rock(P5[3] + V(0, 0, -.03), (.105, .105, .080), ord(s) + int(i), rough=.3, facets=11), [(13, 7), (8, 5), (5, 3), None], scaled(stone(size=.10, moss=.5), .6), f'{s}{i}.tarsus')
loosen(cr, [f'{s}{i}.{x}' for s in 'LR' for i in (1, 2, 3) for x in ('coxa', 'femur', 'tibia', 'tarsus')], .45)
if __name__ == '__main__': main(cr, die=dict(roll=float(os.environ.get('ROLL', 104)), rest=('Blade', 'Hip', 'Skull', 'Horn', 'Flank', 'Heap')))
