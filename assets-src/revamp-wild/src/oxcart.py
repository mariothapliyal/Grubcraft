"""Ox and cart on today's rig (17 bones): the ox by hand, the cart plank by plank."""
import numpy as np
from kit import *
from mats import *
from hamlet import staves, logm

V3 = lambda *a: np.array(a, float); C = 'Cart'
LEG = {'FL': (.27, 1.95), 'FR': (-.27, 1.95), 'HL': (.27, .8), 'HR': (-.27, .8)}


def ox():
    B = Body()
    B.ell((0, 1.06, 1.62), (.34, .43, .50), k=.12).ell((0, 1.00, 1.18), (.385, .43, .50), k=.12).ell((0, 1.10, .74), (.325, .36, .36), k=.12)      # ribs, barrel, haunch
    B.chain([(0, 1.44, 1.92), (0, 1.40, 1.45), (0, 1.40, .95), (0, 1.40, .62), (0, 1.27, .42)], [.09, .07, .075, .085, .07], k=.12).ell((0, 1.42, 1.90), (.15, .16, .25), k=.12)       # back line, withers
    B.cone((0, 1.16, 2.02), (0, 1.15, 2.42), .275, .185, k=.14).cone((0, .92, 2.10), (0, .98, 2.34), .115, .085, k=.10).ell((0, .80, 2.03), (.13, .17, .15), k=.10)      # neck, dewlap, brisket
    B.ell((0, 1.10, 2.52), (.150, .150, .17), k=.08).cone((0, 1.07, 2.58), (0, .925, 2.82), .118, .092, k=.07).ell((0, .885, 2.86), (.105, .080, .075), k=.05).cone((0, .98, 2.52), (0, .87, 2.78), .085, .055, k=.05).ell((0, 1.215, 2.50), (.12, .05, .07), k=.06)     # skull, muzzle, jaw, poll
    n = len(B.q); B.ell((.118, 1.115, 2.60), (.035, .045, .05), k=.04).ell((.060, .905, 2.905), (.030, .032, .03), k=.03)         # brow, nostril wing
    B.ell((.235, 1.02, 1.90), (.125, .33, .22), k=.10, y=(0, 1, -.2)).cone((.265, .82, 1.96), (.27, .52, 1.955), .140, .083, k=.08).ell((.27, .475, 1.965), (.078, .085, .080), k=.04).cone((.27, .43, 1.955), (.27, .17, 1.955), .053, .050, k=.04).ell((.27, .135, 1.965), (.066, .060, .070), k=.03)
    B.ell((.215, 1.03, .72), (.150, .34, .27), k=.10, y=(0, 1, .15)).cone((.255, .85, .76), (.27, .60, .70), .165, .088, k=.09).cone((.262, .78, .60), (.27, .53, .665), .085, .055, k=.08).ell((.27, .49, .700), (.064, .085, .078), k=.04).cone((.27, .45, .715), (.27, .17, .800), .055, .052, k=.04).ell((.27, .135, .81), (.066, .060, .072), k=.03)
    B.ell((.21, 1.33, .82), (.05, .04, .07), k=.08)          # hip bone
    B.mirror(n); B.ell((0, .60, 1.05), (.05, .05, .16), k=.08)
    V, F = B.mesh(.014, 7600, .003, 9)
    def coat(P, N, n):
        x, y, z = P.T; c = mix(hx('#6a4127'), hx('#8c5f3a'), n * 1.3 - .1); c = mix(c, hx('#4a2c1b'), ss(.55, .8, noise(P, 1.7, 4, 8)) * .5); c = mix(c, hx('#3b2517'), ss(.6, .25, y) * .7); c = mix(c, hx('#3f281a'), ss(2.0, 2.2, z) * ss(1.1, 1.35, y) * .5); c = mix(c, hx('#b08d65'), ss(-.35, -.9, N[:, 1]) * ss(.55, .65, y) * .5)
        bl = ss(.07, .05, np.abs(x) + (n - .5) * .05) * ss(2.56, 2.6, z) * ss(-.1, .3, N[:, 1] + N[:, 2] * .4) * ss(.93, .97, y); c = mix(c, hx('#e2d6bd'), bl); c = mix(c, hx('#c4a68c'), ss(2.80, 2.84, z + (n - .5) * .03) * .85); no = np.linalg.norm(np.stack([np.abs(x) - .055, y - .905, z - 2.935], 1) * [1, 1.3, .7], axis=1); c = mix(c, hx('#1c1210'), ss(.026, .016, no)); mo = ss(.006, .002, np.abs(y - .862 + np.abs(x) * .1)) * ss(2.78, 2.82, z); c = mix(c, hx('#2a1a14'), mo * .8)
        e = np.linalg.norm(np.stack([np.abs(x) - .135, y - 1.10, z - 2.63], 1), axis=1); c = mix(c, hx('#2a1a10'), ss(.05, .03, e)); mud = ss(.40, .10, y + (n - .5) * .25); return mix(c, hx('#4d3d2b'), mud * .5)
    def fl(V):
        x, y, z = V.T; f = np.stack([0 * x, -.6 + 0 * x, -1 + 0 * x], 1); l = ss(.85, .6, y)[:, None]; f = f * (1 - l) + V3(0, -1, 0) * l; h = ss(2.35, 2.5, z)[:, None]; return nz(f * (1 - h) + V3(0, -.55, .85) * h)
    P = [Part(V, F, fur(coat, 260, .05, shag=.9, r=.74), flow=fl(V), bone=['Spine', 'Neck', 'Head'] + [f'Leg.{k}.{q}' for k in LEG for q in 'UL'], share=1.2, crease=180)]
    h = horn_('#8d8062', '#3a3127')
    for s, S in ((1, 'L'), (-1, 'R')):
        P.append(tube([(.10 * s, 1.21, 2.50), (.27 * s, 1.215, 2.50), (.43 * s, 1.29, 2.53), (.50 * s, 1.43, 2.57), (.475 * s, 1.56, 2.58)], [.056, .052, .042, .027, .005], h, sides=10, n=18, lump=.05, seed=4, bone='Head', keep=3))
        a, b = V3(.125 * s, 1.17, 2.47), V3(.345 * s, 1.135, 2.44); G = []; f = nz(V3(0, -.35, 1)); u = nz(np.cross(b - a, f)) * s
        for p, w in zip(spline([a, (a + b) / 2 + V3(0, .012, 0), b], 7), (.022, .046, .058, .060, .052, .034, .006)): t = np.linspace(-1, 1, 6); G.append([p + u * w * q + f * w * .7 * (q * q - .4) for q in t])
        P.append(sheet(np.array(G), .014, fur(lambda P, N, n: mix(hx('#5d3a24'), hx('#c4a184'), ss(.2, .7, N[:, 2]) * .6), length=.03), bone='Ear.' + S, crease=180, keep=3)); P.append(ball((surf(V, 1.105, 2.63, side=s) - s * .013, 1.105, 2.63), (.022, .023, .027), eye_(), bone='Head', keep=1))
    P.append(tube([(0, 1.30, .46), (0, 1.22, .385), (0, .92, .345), (0, .58, .375)], [.045, .036, .026, .022], P[0].mat, sides=8, n=11, bone=['Tail', 'Spine'], keep=3)); b = Body(); b.cone((0, .60, .37), (0, .47, .385), .035, .05, k=.03).cone((0, .47, .385), (0, .33, .39), .05, .012, k=.03); v, f = b.mesh(.008, 260, .012, 40); P.append(Part(v, f, fur(lambda P, N, n: mix(hx('#24170f'), hx('#3f2919'), n), length=.06, shag=2), flow=np.tile([0, -1., 0], (len(v), 1)), bone='Tail', crease=180))
    for k, (x, z) in LEG.items():
        for s in (-1, 1): c = x + s * .036; P.append(loft([[(c + s * .003 + hw * np.cos(t) * (1 - .3 * max(0, np.sin(t))), y, z + zz + hl * np.sin(t)) for t in np.linspace(0, 2 * np.pi, 11)[:-1]] for y, zz, hw, hl in ((.10, .005, .030, .060), (.05, .018, .036, .076), (0, .028, .040, .088))], 'hoof', bone=f'Leg.{k}.L', crease=60, keep=2))
    # halter
    a = np.linspace(0, 2 * np.pi, 19)[:-1]; P.append(tube(np.stack([.128 * np.sin(a), .985 + .112 * np.cos(a), 2.715 - .055 * np.cos(a)], 1), .011, 'rope', sides=6, closed=True, bone='Head', keep=1)); [P.append(tube([(s * .125, 1.0, 2.70), (s * .162, 1.08, 2.58), (s * .13, 1.19, 2.46)], .010, 'rope', sides=5, n=8, bone='Head', keep=1)) for s in (1, -1)]
    return P


def wheel(s):
    P = []; b = 'Wheel.L' if s > 0 else 'Wheel.R'; c = V3(.8 * s, .38, -.62); ax = lambda r, a, x=0: c + V3(x, r * np.cos(a), r * np.sin(a)); m = 36; rg = np.random.default_rng(4 + s)
    ring = lambda q, mat, **kw: loft(np.array([[ax(r, a, x) for r, x in q] for a in np.arange(m) * 2 * np.pi / m]), mat, closed=True, crease=45, bone=b, **kw)
    r = ring([(.367, -.034), (.367, .034), (.302, .032), (.296, .026), (.296, -.026), (.302, -.032)], 'plank', keep=3, share=1.3); r.prism = loft(np.array([[ax(r_, a, x) for r_, x in ((.38, -.036), (.38, .036), (.30, .032), (.30, -.032))] for a in np.arange(12) * 2 * np.pi / 12]), 'plank', closed=True, bone=b, crease=45); P.append(r); P.append(ring([(.38, -.030), (.38, .030), (.366, .032), (.366, -.032)], 'iron', keep=1))
    for i in range(8): a = i * np.pi / 4; P.append(tube([ax(.05, a), ax(.18, a), ax(.31, a)], [.026, .019, .021], 'timber', sides=7, n=5, squash=.8, bone=b, keep=3, seed=i)); a += np.pi / 8; P.append(tube([ax(.335, a, -.037), ax(.335, a, .037)], .010, 'iron', sides=6, n=2, bone=b, keep=0, crease=50))
    hub = lathe([(.030, -.075), (.052, -.07), (.075, -.04), (.082, 0), (.075, .04), (.056, .085), (.048, .11), (.02, .112)], 'timber', 14, bone=b, keep=3).move(T(c, np.stack([V3(0, 0, -s), V3(s, 0, 0), V3(0, 1, 0) * 1.], 1))) if False else tube([c - V3(s * .07, 0, 0), c - V3(s * .03, 0, 0), c + V3(s * .03, 0, 0), c + V3(s * .115, 0, 0)], [.060, .082, .082, .052], 'timber', sides=12, n=8, bone=b, keep=3, crease=60)
    P.append(hub); [P.append(tube([c + V3(x - .008, 0, 0), c + V3(x + .008, 0, 0)], r_, 'iron', sides=12, n=2, bone=b, keep=1, crease=50)) for x, r_ in ((s * -.045, .083), (s * .055, .080), (s * .11, .056))]; P.append(tube([c + V3(s * .11, 0, 0), c + V3(s * .135, 0, 0)], .022, 'iron', sides=8, n=2, bone=b, keep=1, crease=50)); return P


def cart():
    P = []; rg = np.random.default_rng(12); sd = lambda: int(rg.integers(999)); X = np.stack([V3(0, 0, 1), V3(0, 1, 0), V3(-1, 0, 0)], 1)
    for i in range(7): P.append(box((2.1 + rg.uniform(-.03, .03), .045, .192), 'plank', (-.594 + i * .198, .80 + rg.uniform(-.004, .004), -.70), X, bevel=.008, warp=.005, nx=4, seed=sd(), bone=C, keep=1))
    P.append(box((2.08, .035, 1.36), 'plank', (0, .795, -.70), X, bone=C, keep=3, seed=2))
    for z in (.22, -.62, -1.55): P.append(beam((-.74, .745, z), (.74, .745, z), .085, .075, 'timber', seed=sd(), bone=C, warp=.006, nx=3))
    for s in (1, -1):
        P.append(beam((s * .60, .745, .30), (s * .60, .745, -1.72), .07, .08, 'timber', seed=sd(), bone=C))
        for i in range(3): P.append(box((2.1 + rg.uniform(-.04, .04), .118, .030), 'plank', (s * .70, .892 + i * .125, -.70), X @ np.diag([1, 1, 1]), bevel=.007, warp=.006, nx=4, seed=sd(), bone=C, keep=2))
        for z in (.28, -.36, -1.02, -1.68): P.append(beam((s * .735, .72, z), (s * .75, 1.31 + rg.uniform(-.03, .03), z), .065, .05, 'timber', (1, 0, 0), seed=sd(), bone=C, bevel=.009, keep=2)); [P.append(ball((s * .772, .892 + i * .125, z), (.008, .011, .011), 'iron', res=1, bone=C, keep=0)) for i in range(3)]
        P.append(tube([(s * .52, 1.36, 2.02), (s * .54, 1.24, 1.55), (s * .56, 1.06, .95), (s * .585, .87, .30), (s * .60, .80, -.10)], [.036, .042, .046, .050, .050], 'timber', sides=9, n=15, lump=.05, seed=3, bone=C, keep=3)); P.append(tube([(s * .52 + .044 * np.cos(a), 1.355 + .044 * np.sin(a), 1.95) for a in np.linspace(0, 6.28, 9)[:-1]], .012, 'rope', sides=5, closed=True, bone=C, keep=0))
    for i in range(3): P.append(box((1.36, .118, .030), 'plank', (0, .892 + i * .125, .335), bevel=.007, seed=sd(), warp=.005, nx=3, bone=C, keep=2)); 
    for i in range(2): P.append(box((1.36, .125, .030), 'plank', (0, .895 + i * .132, -1.745), bevel=.007, seed=sd(), warp=.005, nx=3, bone=C, keep=2))
    P.append(tube([(-.80, .38, -.62), (.80, .38, -.62)], .036, 'timber', sides=8, n=2, bone=C)); P.append(beam((-.66, .42, -.62), (.66, .42, -.62), .10, .12, 'timber', bone=C, seed=5)); [P.append(beam((s * .60, .42, -.62), (s * .60, .74, -.62), .10, .10, 'timber', (1, 0, 0), bone=C, seed=6)) for s in (1, -1)]
    # yoke, bow, traces
    P.append(tube([(-.62, 1.40, 1.98), (-.36, 1.43, 1.97), (-.12, 1.605, 1.95), (.12, 1.605, 1.95), (.36, 1.43, 1.97), (.62, 1.40, 1.98)], [.040, .052, .056, .056, .052, .040], 'timber', sides=10, n=18, bone=C, lump=.05, seed=7)); P.append(tube([(.33, 1.45, 1.96), (.345, 1.12, 2.02), (.22, .84, 2.10), (0, .725, 2.13), (-.22, .84, 2.10), (-.345, 1.12, 2.02), (-.33, 1.45, 1.96)], .021, 'pale', sides=7, n=22, bone=C, keep=2))
    # load
    cl = cloth_('#a48c62', weave=420, dirt=.35)
    for i, (c, r, a) in enumerate((((-.31, 1.06, .02), (.31, .26, .33), 8), ((.32, 1.05, -.06), (.30, .25, .34), -10), ((-.33, 1.05, -1.18), (.29, .25, .32), 20), ((-.02, 1.38, -.42), (.33, .21, .27), 60), ((-.30, 1.05, -.60), (.28, .24, .30), -15))):
        b = Body(); b.ell((0, 0, 0), r, k=.03).ell((0, -r[1] * .55, 0), (r[0] * .92, r[1] * .5, r[2] * .92), k=.12).cone((0, r[1] * .25, r[2] * .80), (0, r[1] * .42, r[2] * 1.12), .075, .045, k=.06).ell((0, r[1] * .52, r[2] * 1.24), (.085, .06, .045), k=.02); v, f = b.mesh(.012, 900, .012, 7); q = Part(v, f, cl, crease=180, bone=C, seed=i, share=.9, keep=3).move(T(c, rot((0, 1, 0), a))); q.flow = nz(np.stack([0 * q.V[:, 0], -1 + 0 * q.V[:, 0], 0 * q.V[:, 0]], 1)); P.append(q)
        P.append(tube([(.05 * np.cos(t), r[1] * .40 + .05 * np.sin(t), r[2] * 1.10) for t in np.linspace(0, 6.28, 9)[:-1]], .012, 'rope', sides=5, closed=True, bone=C, keep=0).move(T(c, rot((0, 1, 0), a))))
    P.append(lathe([(.19, .0), (.235, .14), (.25, .27), (.235, .40), (.19, .54), (.165, .54), (.165, .50), (.01, .50)], staves(.25), 18, (.36, .82, -1.20), bone=C, keep=3, crease=45))
    for y, r in ((.07, .220), (.15, .243), (.39, .243), (.47, .220)): P.append(lathe([(r - .012, y - .016), (r + .006, y - .016), (r + .006, y + .016), (r - .012, y + .016)], 'iron', 18, (.36, .82, -1.20), bone=C, keep=1, crease=40))
    for z in (-.12, -.72): P.append(tube([(-.73, 1.24, z), (-.45, 1.375, z), (-.1, 1.62 if z > -.6 else 1.60, z + (-.13 if z > -.6 else .12)), (.25, 1.48, z), (.73, 1.24, z)], .014, 'rope', sides=6, n=24, bone=C, keep=1))
    for i in range(3): P.append(tube([(.62, 1.18, -.30 - i * .04), (.40, 1.29, -.55 - i * .04), (.62, 1.20, -.95)], .012, 'rope', sides=4, bone=C, keep=0))
    return P


TAILS = {'Spine': ((0, 1.08, .6), (0, 1.12, 1.95), .30), 'Neck': ((0, 1.12, 2.08), (0, 1.12, 2.36), .18), 'Head': ((0, 1.10, 2.52), (0, .92, 2.85), .10), 'Tail': ((0, 1.18, .42), (0, .4, .39)), 'Cart': ((0, .8, -.4), (0, .8, -1)), 'Wheel.L': ((.8, .38, -.62), (.8, .5, -.62)), 'Wheel.R': ((-.8, .38, -.62), (-.8, .5, -.62)), 'Ear.L': ((.12, 1.2, 2.5), (.3, 1.2, 2.5)), 'Ear.R': ((-.12, 1.2, 2.5), (-.3, 1.2, 2.5))}
for k, (x, z) in LEG.items(): TAILS[f'Leg.{k}.U'] = ((x, .80, z), (x, .50, z), .08); TAILS[f'Leg.{k}.L'] = ((x, .42, z), (x, .05, z), .05)
if __name__ == '__main__':
    rig = Rig(OLD + '/creatures/oxcart/oxcart.glb'); build('oxcart', ox() + wheel(1) + wheel(-1) + cart(), (24000, 8000, 2300, 560), 2048, rig, rig.weights(TAILS, soft=.05), sub='creatures', ao_dist=.6)
