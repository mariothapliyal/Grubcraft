"""Gutworms, the smallest Titan-spawn: a living length of gut with a shovel of old bone for a head.
Skeleton and clips borrowed from the Brood Burrowers.    python gutworm.py OUT_DIR [--size 2048] [--holes]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from titan_parts import *
cr = Creature('gutworm', os.environ.get('RIG', '/mnt/project-files/assets-src/grubcraft/brood/burrowers/burrowers.glb')); K = .42
SKIN = ('#43181c', '#c58a78'); W = axis_w(['Head', 'Thorax', 'Abd'], [-.24, .26], .07)
p = Path([V(0, 1.04, .13), V(0, .86, .16), V(0, .60, .225), V(0, .25, .295), V(0, -.10, .345), V(0, -.36, .39), V(0, -.47, .40)]); RP = PchipInterpolator([0, .08, .25, .45, .62, .78, .92, 1], [.035, .095, .180, .240, .225, .185, .160, .140]); NR = 11
b = ringed(p, lambda t: float(RP(t)), NR, groove=.13, xs=lambda a, t: 1 + .05 * np.sin(a * 2 + 9 * t) + .03 * np.sin(5 * a + 14 * t))
def gut(c):
    r = scaled(larva(tone=SKIN, glow=False, team=lambda c: smooth(.0, .25, c.N[..., 2]) * (np.isin(c.get('i').round(), (3, 7)) * smooth(.12, .2, c.get('k')) * smooth(.88, .8, c.get('k')))), K)(c); n = noise(c.P, 6, 3, 3); q = smooth(.1, .55, n) * smooth(.15, .4, c.get('k', .5)) * smooth(.9, .7, c.get('k', .5)) * (1 - r['team'])     # half-digested earth dark through the skin
    r['col'] = mix(r['col'], srgb('#2b1a17'), q * .55); return r
cr.add('Body', b, [(30, b.k0), (18, b.k1), (9, b.k2), (6, [0, .1, .35, .6, 1])], gut, W, feat=ring_feat(b, p.length, r=.17), dens=1.0)
BM = scaled(bone(tone=('#5c4a32', '#c4b088'), moss=.0, crack=1.3, stain=1.8), .45); BD = scaled(bone(tone=('#4a3826', '#a48c62'), moss=0, stain=2), .45); MU = scaled(muscle(tone=('#2c0f10', '#8a3f34'), amp=.010), .4)
# ---- backbone knobs breaking through the skin
kb = []
for i in range(1, 8):
    t = (i + .5) / NR + .05; C, D, S, U = [np.asarray(x) for x in p.at(np.array(t))]; q = C + U * float(RP(t)) * .97; kb.append((spike(q, q + U * .055 * (1 + .3 * np.sin(i * 2)) + V(0, .05, 0), .026, flat=.7, up=(1, 0, 0), sink=.02, tip_r=.005, flare=.012), 'Abd' if q[1] > .26 else 'Thorax'))
horns(cr, 'Knobs', kb, 'Abd', r=7, lods=(4, 2), far=((4, ()), None), mat=BM)
# ---- the head: a bone shovel over a round, toothed gullet
def P_(s, t):
    x = 2 * t - 1; a = np.radians(100) * x * (1 - .25 * s ** 2); w = np.interp(s, [0, .35, .7, 1], [.158, .185, .175, .120]); h = np.interp(s, [0, .35, .7, 1], [.160, .175, .125, .030]); return np.stack([w * np.sin(a), -.27 - .40 * s + .09 * np.abs(x) ** 2.5 * s, .395 + (h + .012 * np.exp(-(x / .1) ** 2)) * np.cos(a) - .055 * s ** 2 + .006 * np.sin(6 * x) * s], -1)
def Q(s, t): n = plate_normal(P_, s, t); q = P_(s, t); return q, n * np.sign((n * (q - np.stack([0 * s, -.27 - .30 * s, .30 + 0 * s], -1))).sum(-1, keepdims=True))
TM = lambda c: smooth(.18, .22, c.get('s')) * smooth(.42, .38, c.get('s')) * (1 - c.get('inner'))
cr.add('Shovel', slab(Q, .030, share=.72, edge=.04, edge_s=.05), [(slab_us(18, .72, .04, 6), slab_vs(12, .05)), (slab_us(12, .72, .04, 4), [0, .05, .35, .65, .95, 1]), ([0, .18, .36, .54, .72, .79, .86, .93, 1], [.04, .5, .97]), ([0, .24, .48, .72, .8133, .9067, 1], [.04, .97])], scaled(bone(tone=('#5c4a32', '#c4b088'), moss=0, crack=1.5, stain=1.8, team=TM), .45), 'Head', feat=lambda u, v: dict(t=v, s=v, len=.4, inner=(u > .72) * 1.0, broke=.7 * (v > .955), dirt=.5 * smooth(.75, 1, v)), dens=1.3)
hp = Path([V(0, -.30, .37), V(0, -.42, .365), V(0, -.56, .345)]); cup = [(0, 0), (0, .115), (.4, .130), (.8, .120), (.96, .108), (1, .090), (.92, .072), (.7, .052), (.5, .03), (.48, 0)]; cf = sweep(hp, cup, xs=lambda a, t: 1 + .04 * np.sin(6 * a)); ck = cf.kv
def mw(c): r = scaled(flesh(tone=('#3a1018', '#a8504e'), fold=30, amp=.010), .4)(c); d = smooth(ck[6], ck[9], c.v); r['emis'] = (d ** 1.5 * .9)[..., None] * srgb(RED); return r
cr.add('Maw', cf, [(20, ck), (13, ck), (8, ck[[0, 1, 3, 5, 7, 9]]), None], mw, 'Head', feat=lambda u, v: dict(len=.4))
C = np.asarray(hp.at(np.array(.94))[0]); hd = unit(V(0, -1, -.14)); te = []
for i in range(12): a = 2 * np.pi * (i + .5) / 12; d = V(np.cos(a), 0, np.sin(a)); q = C + d * .088; te.append(spike(q, q + (hd * .75 - d * .55) * .05, .012, sink=.012, tip_r=.002, n=5))
horns(cr, 'Teeth', te, 'Head', r=6, lods=(3, 1), far=(None, None), mat=BM)
for s, sx in SIDES:
    f = spike(None, None, .030, up=(0, 0, 1), sink=.02, tip_r=.004, flat=.7, pts=[V(sx * .085, -.36, .30), V(sx * .135, -.48, .28), V(sx * .115, -.60, .27), V(sx * .035, -.68, .275)]); cr.add('Jaw' + s, f, [(10, skn(f, np.linspace(.1, .9, 8))), (6, skn(f, [.3, .6])), (4, skn(f, [.5])), None], scaled(horn_mat('#4a321c', '#b39160', '#2a170d', rings=8), .5), f'Mand.{s}', feat=lambda u, v: dict(t=v), dens=1.3)
    for j, (z, y, r) in enumerate(((.47, -.45, .016), (.44, -.50, .012))): cr.add(f'Eye{s}{j}', blob(V(sx * (.150 - .012 * j), y, z - .05), (r, r, r), rx(0) @ np.array([[0, 0, sx], [0, 1, 0], [-sx, 0, 0.]])), [(8, 5), (5, 3), None, None], ember_eye(), 'Head', dens=2)
    aP = [V(sx * .04, -.40, .44), V(sx * .06, -.46, .49), V(sx * .085, -.50, .52), V(sx * .13, -.60, .53), V(sx * .16, -.68, .47)]; f = sweep(Path(aP), [(0, 0), (0, .017), (.3, .012), (.6, .009), (.9, .006), (.96, .010), (1, 0)]); cr.add('Feeler' + s, f, [(6, f.kv), (4, 4), (3, 2), None], gut, lambda X, s=s: (lambda k: {f'Ant.{s}1': 1 - k, f'Ant.{s}2': k})(smooth(-.45, -.53, X[:, 1])), feat=lambda u, v: dict(k=.5, i=0.0))
LG = {'1': ((.11, -.13, .33), (.16, -.16, .34), (.28, -.33, .38), (.30, -.49, .18), (.30, -.57, 0)), '2': ((.10, .07, .33), (.16, .07, .34), (.31, .05, .48), (.43, .08, .20), (.46, .09, 0)), '3': ((.09, .20, .33), (.15, .21, .34), (.31, .33, .49), (.43, .46, .20), (.46, .51, 0))}
for i, q in LG.items():
    for s, sx in SIDES: bone_leg(cr, s + i, [V(sx * a, b_, c) for a, b_, c in q], .026, BD if i == '2' else BM, MU, claw=.075, fat=1.15)
loosen(cr, [f'{s}{i}.{x}' for s in 'LR' for i in (1, 2, 3) for x in ('coxa', 'femur', 'tibia', 'tarsus')], .40)
if __name__ == '__main__': main(cr, die=dict(roll=float(os.environ.get('ROLL', 140)), rest=('Body', 'Shovel')))
