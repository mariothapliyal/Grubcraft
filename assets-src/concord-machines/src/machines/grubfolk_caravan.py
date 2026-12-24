"""Grubfolk Caravan: a village wagon of bare timber, wicker and undyed cloth behind an ox, on the Caravan's rig and clips.
The ox is the villagers' oxcart beast (revamp/wild/oxcart), refitted to the horse joints."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from mach import *; from rig import accessor
OXD = '/mnt/project-files/assets-src/revamp/wild/oxcart'
mats.SPEC.update(ox=dict(mats.SPEC['face'], crevd=.3, rough=.72, bump=.5, fine=.5, finesc=260, scan='Leather030', sc=5, slum=.25, grime=('#5a4532', .25)),
    wicker=dict(mats.SPEC['rope'], base='#8d6b3e', dark='#5b4022', edge='#c2a068', grime=('#33240f', .4), tone=.25, slum=.6), oak=dict(mats.SPEC['wood'], base='#8a6a45', dark='#54391f', edge='#b8976a', rough=.82, bump=.8, slum=1.3, grime=('#33271a', .45), streak=.35),
    hay=dict(mats.SPEC['rope'], base='#b79a52', dark='#7d652c', edge='#dcc584', tone=.35), clay=dict(base='#9a5a38', dark='#6d3a22', var=8, crev='#22120a', crevd=.8, edge='#c98a62', edged=.5, scan='Rock035', sc=3, slum=.4, bump=.3, rough=.85, grime=('#4a3a28', .4)))
U = Unit('Grubfolk Caravan', 'concord/caravan/caravan.glb', slug='grubfolk-caravan', budget=(34000, 10500, 2700, 900)); U.ext = .025
B = 'Cart'; W, Y0, Y1, Z0, Z1 = .50, .98, 1.40, -4.0, -1.25; O = (0, 1, 0); L = Z1 - Z0; ZM = (Z0 + Z1) / 2
# --- the ox
r = Rig(f'{OXD}/oxcart_lod0.glb'); a = r.j['meshes'][0]['primitives'][0]; g = lambda n: accessor(r.j, r.b, a['attributes'][n]).astype(float); V, UV, J, Wt = g('POSITION'), g('TEXCOORD_0'), g('JOINTS_0').astype(int), g('WEIGHTS_0'); F = accessor(r.j, r.b, a['indices']).reshape(-1, 3).astype(int); dom = np.array(r.names)[J[np.arange(len(J)), Wt.argmax(1)]]
ok = ~np.isin(dom, ['Root', 'Cart', 'Wheel.L', 'Wheel.R']); F = F[ok[F].all(1)]; u, i = np.unique(F.ravel(), return_inverse=True); V, UV, dom, F = V[u], UV[u], dom[u], i.reshape(-1, 3); log('ox', len(F), V.min(0).round(2), V.max(0).round(2))
k = .84; zf = lambda z: np.interp(z, [.3, .8, 1.95, 2.05, 3.2], [-.96 + .06, -.46, .47, .56, .56 + 1.15 * k]); Q = np.stack([V[:, 0] * k * .80, V[:, 1] * k, zf(V[:, 2])], 1)
leg = np.array([d.startswith('Leg') for d in dom]); side = np.where(V[:, 0] > 0, 'L', 'R'); fr_ = np.array(['.F' in d for d in dom])
def ow(P):
    from scipy.spatial import cKDTree
    T = ow.t = getattr(ow, 't', None) or cKDTree(Q); d, q = T.query(P, k=1); n = len(P); M = np.zeros((n, len(U.rig.names))); ix = U.rig.i; y, z = P[:, 1], P[:, 2]
    lg = leg[q].astype(float); up = smooth(y, .56, .74); lg = lg * (1 - up); body = 1 - lg
    hd = np.isin(dom[q], ['Head', 'Ear.L', 'Ear.R']); nk = dom[q] == 'Neck'; tl = dom[q] == 'Tail'
    s1 = smooth(z, -.42, -.12); s2 = smooth(z, -.10, .18); n1 = smooth(z, .44, .64); n2 = smooth(z, .66, .80); h1 = smooth(z, .78, .92)
    for nm, w in (('H_Pelvis', 1 - s1), ('H_Spine1', s1 * (1 - s2)), ('H_Spine2', s2 * (1 - n1)), ('H_Neck1', n1 * (1 - n2)), ('H_Neck2', n2 * (1 - h1)), ('H_Head', h1)): M[:, ix[nm]] += body * w * ~hd * ~tl
    M[hd, ix['H_Head']] = 1; M[tl] = 0
    for nm, w in (('H_Tail1', smooth(y, .86, 1.0)), ('H_Tail2', 1 - smooth(y, .86, 1.0))): M[tl, ix[nm]] = w[tl]
    for f in (0, 1):
        for sd in 'LR':
            m = (fr_[q] == bool(f)) & (side[q] == sd); c = ['H_FUpper.', 'H_FLower.', 'H_FCannon.', 'H_FHoof.'] if f else ['H_HUpper.', 'H_HLower.', 'H_HCannon.', 'H_HHoof.']; a1, a2, a3 = smooth(y, .44, .58), smooth(y, .28, .40), smooth(y, .08, .16)
            for nm, w in ((c[0], a1), (c[1], (1 - a1) * a2), (c[2], (1 - a1) * (1 - a2) * a3), (c[3], (1 - a1) * (1 - a2) * (1 - a3))): M[m, ix[nm + sd]] += (lg * w)[m]
    return M
U.add('Ox', (Q, F), 'ox', ow, 6500, dens=1.35, imp=1.5); p = U.parts[-1]; assert len(p['V']) == len(Q); p['skuv'] = np.c_[UV[:, 0], 1 - UV[:, 1]]; U.skin = f'{OXD}/albedo.png'; p['fix'] = True
q_, iv = np.unique(Q.round(5), axis=0, return_inverse=True); f2 = iv.ravel()[F]; f2 = f2[(f2[:, 0] != f2[:, 1]) & (f2[:, 1] != f2[:, 2]) & (f2[:, 0] != f2[:, 2])]; p['low'] = modded(q_, f2, [])[:2]
# --- wagon: rough oak frame, split boards, wicker sides
for s in (1, -1): beam(U, f'Sill{s}', (s * .34, .88, Z0 - .06), (s * .34, .88, Z1 + .14), .11, .13, 'oak', B, bev=.02)
for i, z in enumerate((-3.85, -3.2, -1.85, -1.35)): beam(U, f'Bol{i}', (-.50, .80 if i in (1, 2) else .88, z), (.50, .80 if i in (1, 2) else .88, z), .12, .12, 'oak', B, far=False, bev=.02)
for z in (-1.85, -3.2): beam(U, f'Axle{z}', (-.62, .62, z), (.62, .62, z), .09, .09, 'oak', B, far=False); beam(U, f'Spring{z}', (-.40, .71, z), (.40, .71, z), .10, .14, 'oak', B, far=False)
m = box((0, .965, ZM), (2 * W, .05, L)); slab(U, 'Floor', planks((0, .965, Z0), (0, .965, Z1), (1, 0, 0), 2 * W, 5, .045, O, seed=1, mat='oak'), m, B)
def woven(a, b, h, n, up, stakes, rows=11, seed=0):
    """wicker hurdle: withies running a -> b in and out of upright stakes"""
    r = np.random.default_rng(seed); a, b = A3(*a), A3(*b); up = nz(up); n = nz(n); D = b - a; o = []
    for s in np.linspace(0, 1, stakes): o.append(tube([a + D * s - up * h * .5, a + D * s + up * (h * .5 + r.uniform(.01, .05))], .012, 7))
    for k in range(rows): t = np.linspace(-.01, 1.01, stakes * 5); o.append(tube([a + D * x + up * h * ((k + .5) / rows - .5 + .004 * np.sin(x * 9 + k)) + n * .015 * np.cos(np.pi * (x * (stakes - 1) + k)) for x in t], h / rows * .52, 6, flat=.6, hint=n))
    return join(*o)
for s in (1, -1):
    up = nz(A3(s * .13, 1, 0)); n = nz(A3(s, -.13, 0)); a, b = A3(s * (W + .03), (Y0 + Y1) / 2, Z0), A3(s * (W + .03), (Y0 + Y1) / 2, Z1); h = Y1 - Y0; slab(U, f'Side{s}', [(woven(a, b, h, n, up, 19, seed=s + 1), 'wicker'), (obox(a, b, h, .012, n), 'void')], obox(a, b, h, .05, n), B, dens=1.3)
    for i, z in enumerate(np.linspace(Z0 + .03, Z1 - .03, 5)): c = A3(0, 0, z) + a * [1, 1, 0] + n * .035; beam(U, f'Post{s}{i}', c - up * h * .62, c + up * (h * .58 + .05 * (i % 2)), .06, .05, 'oak', B, up=n, far=i in (0, 4), bev=.012); lash(U, f'PL{s}{i}', c + up * h * .42, up, .048, .06, B)
    r_ = A3(s * (W + .085), Y1 - .03, 0); U.add(f'Rail{s}', [(tube([r_ + [.006 * np.sin(q * 3), .010 * np.sin(q * 2.1 + s), q] for q in np.linspace(Z0 - .08, Z1 + .08, 24)], .030, 12), 'oak')], '', B, low=tube([r_ + [0, 0, Z0 - .08], r_ + [0, 0, Z1 + .08]], .031, 6), g2=(f'Rail{s}', 'mesh', tube([r_ + [0, 0, Z0 - .08], r_ + [0, 0, Z1 + .08]], .034, 3)), g3=('drop',))
for e, z in ((-1, Z0), (1, Z1)): a, b = A3(-W - .02, Y0 + .2, z), A3(W + .02, Y0 + .2, z); slab(U, f'End{e}', planks(a, b, O, .40, 3, .04, (0, 0, e), seed=8 + e, mat='oak') + [(join(*[box((x, Y0 + .2, z + e * .025), (.055, .44, .025)) for x in (-.38, .38)]), 'oak', [BV(.008)])], obox(a, b, .40, .055, (0, 0, e)), B, dens=1.2)
b = box((0, 1.43, -1.50), (1.02, .05, .28)); slab(U, 'Seat', [(b, 'oak', [BV(.016)])], b, B); U.add('Fleece', [(lambda V, F: (V + fbm(V, 26, 3, 2)[:, None] * [[.01, .02, .01]], F))(*modded(*box((-.12, 1.475, -1.50), (.52, .05, .32)), [('SUBSURF', dict(levels=4))])[:2]) + ()] and [((lambda m: (m[0] + fbm(m[0], 26, 3, 2)[:, None] * A3(.012, .022, .012), m[1]))(modded(*box((-.12, 1.475, -1.50), (.52, .06, .32)), [('BEVEL', dict(width=.02, segments=2)), ('SUBSURF', dict(levels=4))])), 'linen')], '', B, low=box((-.12, 1.475, -1.50), (.52, .06, .32)), g2=('drop',), g3=('drop',))
# load: baskets of roots, sacks, casks, clay jars, hay
def basket(n, c, rad, h, fill='clay', seed=0):
    c = A3(*c); r = np.random.default_rng(seed); w = lambda y: rad * (.80 + .20 * np.clip(y / h, 0, 1) ** .7); o = [tube([c + [np.sin(q) * (w(y) + .006 * np.cos(np.pi * (q * 16 / np.pi / 2 * 2 + k))), y, np.cos(q) * (w(y) + .006 * np.cos(np.pi * (q * 16 / np.pi / 2 * 2 + k)))] for q in np.linspace(0, 2 * np.pi, 65)], h / 9 * .55, 6) for k in range(9) for y in [h * (k + .5) / 9]] + [ring(c + [0, h, 0], w(h), .017, O, 30, 8)]; hb = [ring(c + [0, h, 0], w(h) * .98, .012, (0, 0, 1), 26, 6)]
    q = [tf(ball((0, 0, 0), r.uniform(.045, .06), 12, 8, (1, .85, 1.2)), ry(r.uniform(0, 180)), c + [np.sin(t) * d, h * .98 + .02 * (d < .05), np.cos(t) * d]) for t, d in [(r.uniform(0, 6.28), r.uniform(0, .75) * rad) for _ in range(16)]]; lo = lath([(rad * .80, 0), (w(h) + .02, h), (rad * .5, h + .045), (0, h + .055)], 12, c); U.add(n, [(join(*o, *hb), 'wicker'), (join(*q), fill), (lath([(rad * .78, .01), (w(h) - .01, h - .02), (0, h - .02)], 16, c), 'void')], '', B, low=lo, g1=(n, 'mesh', lath([(rad * .80, 0), (w(h) + .02, h), (0, h + .05)], 8, c)), g2=(n, 'mesh', lath([(rad * .80, 0), (w(h) + .02, h), (0, h + .05)], 5, c)), g3=('drop',), dens=1.1)
basket('Bask1', (.27, .99, -1.86), .20, .36, 'linen', 1); basket('Bask2', (-.24, .99, -1.92), .22, .40, 'clay', 2); basket('Bask3', (.02, .99, -2.34), .20, .42, 'hay', 3)
for i, (x, y, z, k) in enumerate(((.28, 1.12, -2.72, 1.05), (-.26, 1.12, -2.62, 1.1), (.0, 1.13, -2.95, 1.1), (.02, 1.36, -2.70, .95), (-.28, 1.12, -3.2, 1.0))):
    V, F = ball((0, 0, 0), 1, 26, 18); V = V * [.20 * k, .17 * k, .22 * k]; V[:, 1] = np.where(V[:, 1] < -.10, -.10, V[:, 1]); V = V * (1 + .10 * fbm(V, 7, 3, i)[:, None]); nk = tube([(0, .13 * k, 0), (.01, .19 * k, 0), (.02, .22 * k, .01), (.05, .27 * k, .02)], [.07, .032, .035, .07], 14); R = ry(i * 50) @ rx(50 if i == 3 else 0); gg = (f'Sack{i}', 'mesh', ball((x, y - .01, z), .19 * k, 6, 4, (1, .9, 1))); U.add(f'Sack{i}', [(tf((V, F), R, (x, y, z)), 'linen'), (tf(nk, R, (x, y, z)), 'linen'), (tf(ring((.012, .195 * k, 0), .036, .010, O, 16, 6), R, (x, y, z)), 'rope')], '', B, tri=190, g2=gg, g3=gg if i == 3 else ('drop',), dens=.9)
jar = [(.07, 0), (.12, .08), (.145, .18), (.12, .28), (.065, .33), (.06, .36), (.08, .38), (.05, .38), (.0, .34)]
for i, (x, z, s_) in enumerate(((.30, -3.15, 1.15), (.28, -3.50, 1.0), (.0, -3.45, 1.05), (-.27, -3.62, 1.1))): turned(U, f'Jar{i}', [(a_ * s_, b_ * s_) for a_, b_ in jar], (x, .99, z), 'clay', B, n=26, n0=11, n1=7, far=False, low=[(a_ * s_, b_ * s_) for a_, b_ in ((.07, 0), (.145, .17), (.065, .33), (.08, .38), (0, .36))])
# bowed cover of undyed, patched cloth on bent ash hoops
def hoop(z, k=1.0, n=21): a = np.linspace(-1, 1, n); return np.array([(W * 1.16 * k * np.sin(q * np.pi / 2), 1.42 + .60 * k * np.cos(q * np.pi / 2) ** .8, z) for q in a])
ZA, ZB = -2.35, -4.0
for i, z in enumerate((-1.75, ZA, -2.9, -3.45, ZB)): c = hoop(z, .985); U.add(f'Hoop{i}', [(tube(c, .019, 10), 'oak')], '', B, low=tube(c[::3], .019, 5), g2=(f'Hoop{i}', 'mesh', tube(c[::5], .02, 3)) if i == 0 else ('drop',), g3=(f'Hoop{i}', 'mesh', tube(c[::5], .02, 3)) if i == 0 else ('drop',), dens=.6)
sg = lambda v: 1 - .06 * abs(np.sin(v * 3 * np.pi)); fx = lambda V, F, n: (V, F if np.cross(V[F[n][1]] - V[F[n][0]], V[F[n][2]] - V[F[n][0]])[1] > 0 else [f[::-1] for f in F])
S_ = lambda zz, off, n=29: fx(*grid(np.array([[p + nz(p - [0, 1.42, p[2]]) * (off + .006 * np.sin(z * 24 + k)) for k, p in enumerate(hoop(z, sg((z - ZA) / (ZB - ZA)), n))] for z in zz])), n // 2)
def cov(n, t=.012): zs = (ZA + .05, ZB - .06); V, F = fx(*grid(np.array([hoop(z, k, n) for z, k in ((zs[0], 1), (sum(zs) / 2, .97), (zs[1], 1))])), n // 2); k = len(V); return np.concatenate([V, (V - [0, 1.42, 0]) * [.975, .975, 1] + [0, 1.42, 0]]), F + [tuple(i + k for i in f[::-1]) for f in F]
U.add('Cover', S_(np.linspace(ZA + .06, ZB - .06, 36), 0), 'shroud', B, 560, sheet=True, th=.010, g1=('Cover', 'mesh', cov(11)), g2=('Cover', 'mesh', cov(7)), g3=('Cover', 'mesh', cov(5)), dens=1.4)
def patch(n, z0, z1, k0, k1, mat): P = np.array([[p + nz(p - [0, 1.42, p[2]]) * .012 for p in hoop(z, sg((z - ZA) / (ZB - ZA)), 61)[k0:k1]] for z in np.linspace(z0, z1, 8)]); V, F = fx(*grid(P), (k1 - k0) // 2); U.add(n, (V, F), mat, B, 40, sheet=True, th=.004, g1=('drop',), g2=('drop',), g3=('drop',), dens=.9)
patch('Patch1', -2.62, -2.95, 14, 23, 'wool_brown'); patch('Patch2', -3.25, -3.55, 38, 47, 'linen'); patch('Patch3', -3.55, -3.80, 20, 28, 'wool_grey')
for i, z in enumerate((-2.62, -3.72)): c = hoop(z, sg((z - ZA) / (ZB - ZA)) + .02, 25); U.add(f'Tie{i}', [(tube(c, .010, 8), 'rope')], '', B, low=tube(c[::3], .011, 3), g2=('drop',), g3=('drop',), dens=.5)
# pole, yoke, traces; tools and a bucket hung on the back
for s in (1, -1):
    c = bez([(s * .32, .90, -1.15), (s * .37, .95, -.75), (s * .38, .98, -.1), (s * .33, 1.06, .52)], 16); U.add(f'Shaft{s}', [(tube(c, np.linspace(.036, .026, 16) * (1 + .08 * np.sin(np.arange(16) * 1.7)), 12), 'oak')], '', B, low=tube(c[::3], np.linspace(.036, .026, 6), 6), g1=(f'Shaft{s}', 'mesh', tube(c[::5], .032, 4)), g2=(f'Shaft{s}', 'mesh', tube(c[::5], .032, 3)), g3=(f'Shaft{s}', 'mesh', tube(c[[0, 6, 15]], .032, 3)))
c = A3(-.20, 1.0, Z0 - .17); turned(U, 'Bucket', [(.075, 0), (.10, .20), (.085, .20), (.065, .02), (0, .02)], c - [0, .12, 0], 'oak', B, far=False, n0=10); U.add('BucketRope', [(tube(bez([c + [-.09, .08, 0], c + [0, .24, .03], c + [.09, .08, 0]], 14), .008, 8), 'rope')], '', B, low=tube([c + [-.09, .08, 0], c + [0, .24, .03], c + [.09, .08, 0]], .009, 3), g2=('drop',), g3=('drop',), dens=.4)
for i, (x, l) in enumerate(((.24, 1.75), (.33, 1.62))): beam(U, f'Tool{i}', (x, .80, Z0 - .10), (x + .03, .80 + l * .8, Z0 - .07), .032, .032, 'oak', B, far=False, bev=.01)
hayf = np.random.default_rng(7); hy = [tube([A3(x, 1.0, z), A3(x + hayf.normal(0, .06), 1.0 + hayf.uniform(.05, .13), z + hayf.normal(0, .08)), A3(x + hayf.normal(0, .12), 1.0 + hayf.uniform(.0, .16), z + hayf.normal(0, .14))], .0045, 4) for x, z in zip(hayf.uniform(-.44, .44, 500), hayf.uniform(-3.95, -3.35, 500))]; mh = box((0, 1.03, -3.65), (.92, .10, .62)); slab(U, 'Hay', [(join(*hy), 'hay'), (box((0, 1.02, -3.65), (.92, .09, .62)), 'hay')], mh, B, far=False, dens=.8)
for n, s, z in (('0.L', 1, -1.85), ('0.R', -1, -1.85), ('1.L', 1, -3.2), ('1.R', -1, -3.2)): wheel(U, f'W{n}', (s * .665, .62, z), .615, f'Wheel{n}', s, spokes=10, w=.085, hub=.115, seg=22, wood='oak', iron='wood_dark')
for p in U.parts:
    p['mat'] = ['wood_dark' if q in ('iron',) else q for q in p['mat']]
U.build('/tmp/cc/out/grubfolk-caravan')
