"""Bile Toads of the fords and bogs: a squat, warty sac of bile with a mouth across the whole of its face.
Skeleton and clips borrowed from the Brood Spitters.    python bile_toad.py OUT_DIR [--size 2048] [--holes]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from titan_parts import *
cr = Creature('bile-toad', os.environ.get('RIG', '/mnt/project-files/assets-src/grubcraft/brood/spitters/spitters.glb')); BILE = '#e0c02c'
def W(X):
    h = smooth(-.18, -.32, X[:, 1]); a = smooth(.08, .30, X[:, 1]) * (1 - h); t = smooth(.54, .68, X[:, 2]) * smooth(.02, .22, X[:, 1]); o = 1 - h; return dict(Head=h, Thorax=o * (1 - a) * (1 - t), Abd=o * a * (1 - t), Abd2=o * t)
tm = lambda c: smooth(.50, .55, c.P[..., 2] + .03 * noise(c.P, 9, 2, 3)) * smooth(.05, .02, np.abs(np.abs(c.P[..., 0]) - .17)) * smooth(-.18, -.12, c.P[..., 1])
SK = wart(team=tm); SL = wart()
p = Path([V(0, .55, .34), V(0, .40, .375), V(0, .16, .385), V(0, -.08, .41), V(0, -.26, .45), V(0, -.40, .46)])
bd = sweep(p, [(0, 0), (.0, .05), (.03, .13), (.14, .235), (.32, .300), (.50, .305), (.68, .270), (.84, .225), (1, .17), (1, 0)], rx=1.10, ry=1.0, xs=lambda a, t: 1 + .05 * np.sin(3 * a + 5 * t) * np.sin(6 * t) - .07 * np.exp(-((np.sin(a) + 1) / .3) ** 2) + .05 * np.exp(-((np.abs(np.cos(a)) - .75) / .12) ** 2) * (np.sin(a) > 0) * smooth(.3, .6, t)); k = bd.kv
cr.add('Body', bd, [(34, np.unique(np.r_[k, np.linspace(k[3], k[-2], 18)])), (20, np.unique(np.r_[k[[0, 1]], np.linspace(k[2], k[-2], 9), 1])), (11, k[[0, 2, 3, 5, 7, 9]]), (7, k[[0, 2, 4, 6, 9]])], SK, W, dens=1.0)
# ---- the head: a flat lid and a slack jaw round a wet gape
def lid(x): return 1 + .10 * np.exp(-((np.abs(x[..., 0]) - .55) / .2) ** 2) * (x[..., 2] > 0) - .06 * np.exp(-(x[..., 0] / .2) ** 2) * (x[..., 2] > 0)
cr.add('Lid', blob(V(0, -.375, .515), (.265, .225, .125), rx(-6), xs=lid), [(30, 16), (18, 10), (10, 6), (6, 4)], SL, 'Head', dens=1.2)
cr.add('Jaw', blob(V(0, -.355, .395), (.262, .222, .085), rx(4), xs=lambda x: 1 + .03 * np.sin(9 * x[..., 0])), [(28, 12), (17, 8), (9, 5), (6, 3)], SL, 'Head', dens=1.1)
def gape(c): r = scaled(flesh(tone=('#2c0d14', '#93403f'), fold=30, amp=.008), .5)(c); g = smooth(.25, -.5, c.N[..., 1]) * .0 + smooth(-.42, -.30, c.P[..., 1]); r['emis'] = (g * .35)[..., None] * srgb(BILE); r['rough'] = r['rough'] * .6; return r
cr.add('Gape', blob(V(0, -.355, .452), (.245, .205, .075)), [(24, 8), (14, 6), (8, 4), None], gape, 'Head', feat=lambda u, v: dict(len=.4))
# the throat bag that swells before it spits
cr.add('Throat', blob(V(0, -.27, .315), (.185, .17, .125), rx(-14)), [(24, 14), (14, 9), (8, 5), None], scaled(sac_skin(lit=.40, tone=('#54411a', '#c99f32'), vein='#5a2418', glow=BILE), .45), lambda X: (lambda h: dict(Head=h, Thorax=1 - h))(smooth(-.16, -.30, X[:, 1])), dens=1.0)
te = []
for i, a in enumerate(np.linspace(-68, 68, 15)):
    r = np.radians(a); q = V(.245 * np.sin(r), -.355 - .207 * np.cos(r), .425); te.append(spike(q, q + V(np.sin(r) * .01, -.01 * np.cos(r), .040 + .012 * (i % 3)), .011, sink=.012, tip_r=.0015, n=5))
    if i % 2: q2 = q + V(0, 0, .055); te.append(spike(q2, q2 - V(0, 0, .038), .010, sink=.012, tip_r=.0015, n=5))
BM = scaled(bone(moss=0, stain=2), .4); horns(cr, 'Teeth', te, 'Head', r=6, lods=(3, 1), far=((3, ()), None), mat=BM)
EY = lambda u, v: dict(sx=np.sin(np.pi * v) * np.cos(2 * np.pi * u) * .5)
for s, sx in SIDES:
    f = spike(None, None, .026, up=(0, 0, 1), sink=.03, tip_r=.003, pts=[V(sx * .185, -.47, .40), V(sx * .225, -.54, .43), V(sx * .225, -.58, .50), V(sx * .195, -.585, .57)]); cr.add('Tusk' + s, f, [(9, skn(f, np.linspace(.1, .9, 7))), (6, skn(f, [.3, .6])), (4, skn(f, [.5])), None], scaled(horn_mat('#4a321c', '#b39160', '#2a170d', rings=8), .5), f'Mand.{s}', feat=lambda u, v: dict(t=v), dens=1.3)
    z = unit(V(sx * .62, -.62, .48)); x = unit(np.cross(V(0, 0, 1), z)); R = np.stack([x, np.cross(z, x), z], 1); e = V(sx * .165, -.385, .640)
    cr.add('Eye' + s, blob(e, .052, R), [(16, 10), (10, 6), (6, 4), None], ember_eye('#f0b428', slit=True), 'Head', feat=EY, dens=1.8)
    cr.add('Brow' + s, blob(e + V(0, .022, .002), (.062, .060, .062), R, xs=lambda q: 1 - .5 * smooth(.35, .8, q[..., 2])), [(16, 10), (10, 6), (6, 4), None], SL, 'Head', dens=1.0)
    aP = [V(sx * .05, -.52, .55), V(sx * .06, -.565, .575), V(sx * .075, -.61, .57), V(sx * .08, -.645, .52), V(sx * .075, -.655, .45)]; f = sweep(Path(aP), [(0, 0), (0, .016), (.3, .012), (.7, .009), (.9, .011), (1, 0)]); cr.add('Barbel' + s, f, [(7, f.kv), (5, 4), None, None], SL, lambda X, s=s: (lambda k: {f'Ant.{s}1': 1 - k, f'Ant.{s}2': k})(smooth(.56, .50, X[:, 2])), feat=lambda u, v: dict(limb=1.0))
# ---- bile sacs piled on the back, straining through the hide
BS = scaled(sac_skin(lit=.62, tone=('#5a4312', '#d9ae2c'), vein='#5a2418', glow=BILE), .5)
for i, (x, y, z, r, sd) in enumerate(((0, .27, .70, .165, 0), (-.165, .14, .655, .105, 1), (.160, .17, .660, .115, 2), (.03, .06, .70, .095, 3), (-.06, .43, .60, .100, 4), (.13, .39, .575, .075, 5))):
    cr.add(f'Sac{i}', blob(V(x, y, z), (r, r, r * .95), xs=lambda q, sd=sd: 1 + .05 * np.sin(4 * q[..., 0] + sd) * np.sin(5 * q[..., 1])), [(22, 13), (13, 8), (8, 5), (5, 3) if i in (0, 2) else None], BS, 'Abd2' if i in (0, 3, 4, 5) else W, dens=.95)
    cr.add(f'Ruff{i}', (lambda c, r, i: lambda u, v: (lambda a, w: np.stack([c[0] + np.cos(a) * (r * .97 + .028 * np.cos(w)), c[1] + np.sin(a) * (r * .97 + .028 * np.cos(w)), c[2] - r * .30 + .030 * np.sin(w) + .012 * np.sin(3 * a + i)], -1))(2 * np.pi * u, 2 * np.pi * v))(V(x, y, z), r, i), [(20, 7), (12, 5), (7, 3), None], SL, 'Abd2' if i in (0, 3, 4, 5) else W, dens=.7)
F = {'1': (((.13, -.13, .40), (.20, -.15, .42), (.30, -.27, .42), (.40, -.40, .17), (.42, -.44, 0)), (.10, .105, .085, .066, .055, .040, .038)), '3': (((.13, .20, .40), (.22, .22, .42), (.33, .34, .50), (.42, .46, .19), (.42, .40, 0)), (.14, .165, .150, .088, .070, .046, .042))}
for i, (q, rs) in F.items():
    for s, sx in SIDES: soft_leg(cr, s + i, [V(sx * a, b, c) for a, b, c in q], rs, SL, toe=.125 if i == '1' else .16, tr=.017, toes=(-45, -12, 22, 55) if s == 'L' else (-55, -22, 12, 45))
loosen(cr, [f'{s}{i}.{x}' for s in 'LR' for i in (1, 2, 3) for x in ('coxa', 'femur', 'tibia', 'tarsus')], .62)
if __name__ == '__main__': main(cr, die=dict(roll=float(os.environ.get('ROLL', 118)), rest=('Body', 'Lid', 'Sac')))
