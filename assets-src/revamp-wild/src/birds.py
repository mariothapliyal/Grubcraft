"""Birds on today's rigs: crow, dove, heron. Real blade feathers in wings and tail."""
import sys
import numpy as np
from kit import *
from mats import *


def feather(base, vane='#17181d', tip=None, sheen=None, bar=None, r=.42):
    def f(c):
        u, v, s = c.attr.T; q = np.abs(v - .5) * 2; barb = np.sin((u * 34 - q * 5.5) * np.pi * 2 + noise(c.P.astype(float), 60, 2, 3) * 5) * .5 + .5; sh = ss(.10, .04, q); n = noise(c.P.astype(float), 30, 3, 8)
        col = mix(hx(vane), hx(base), .35 + .4 * barb + .4 * (n - .3)); col = mix(col, hx(base) * 1.5 + .02, sh * .5)
        if sheen: col = mix(col, hx(sheen), ss(.3, .8, n) * .35)
        if bar: col = mix(col, hx(bar[0]), ss(bar[1] - .03, bar[1], u) * ss(bar[2] + .03, bar[2], u))
        if tip: col = mix(col, hx(tip), ss(.72, .88, u))
        return dict(c=col * (1 - .35 * ss(.75, 1, q))[:, None], h=barb * .0004 + sh * .0014, r=r + .15 * barb)
    return f


def blade(a, b, w, up, mat, sag=.0, curl=.02, n=6, t=.0016, **kw):
    """one flight feather from a to b, lying flat to `up`"""
    a, b, up = np.asarray(a, float), np.asarray(b, float), nz(up); L = np.linalg.norm(b - a); d = (b - a) / L; s = nz(np.cross(up, d)); u = np.linspace(0, 1, n); ww = w * np.array([np.interp(x, [0, .12, .4, .8, .93, 1], [.25, .7, 1, .95, .65, .12]) for x in u]); G = [[a + d * L * x - up * sag * x * x + s * r * q - up * r * curl * 8 * q * q for q in (-1, 0, 1)] for x, r in zip(u, ww)]
    return sheet(np.array(G), t, mat, **kw)


def wings(P, h, M, primN, secN, primL, secL, pw, sw, top, cov, body_mat, span, thick=.016, coverts=True, fold=.75):
    """h: rig heads. primaries on .T fan out from the hand, secondaries on .U trail back"""
    for sd, S in ((1, 'L'), (-1, 'R')):
        U, W = h[f'Wing.{S}.U'], h[f'Wing.{S}.T']; tip = V3(sd * span[0], U[1], span[1]); up = V3(0, 1, 0); mir = lambda p: p
        B = Body(); B.chain([U - V3(sd * .02, .0, 0), U * .5 + W * .5 + V3(0, .006, .018), W], [thick * 1.3, thick, thick * .8], k=.02, side=(0, 1, 0), sq=.65); a = Body(); a.chain([W, W * .55 + tip * .45, W * .2 + tip * .8], [thick * .8, thick * .6, thick * .3], k=.02, side=(0, 1, 0), sq=.65)
        v, f = B.mesh(thick * .28, 380); P.append(Part(v, f, body_mat, flow=np.tile([sd * .5, 0, -1.], (len(v), 1)), bone=f'Wing.{S}.U')); v, f = a.mesh(thick * .24, 300); P.append(Part(v, f, body_mat, flow=np.tile([sd * 1., 0, -.6], (len(v), 1)), bone=f'Wing.{S}.T'))
        for i in range(secN):
            t = i / (secN - 1); p = (U + V3(sd * .01, 0, 0)) * (1 - t) + W * t + V3(0, -.003 - .0012 * (i % 2), 0); l = secL * (.82 + .18 * np.sin(np.pi * (t * .8 + .2))); P.append(blade(p, p + V3(sd * l * (.45 + .35 * t), -.010, -l * .85), sw, up, M, sag=.01, bone=f'Wing.{S}.U', keep=2 if i % 2 == 0 else 1, share=1.2))
        for i in range(primN):
            t = i / (primN - 1); p = W * (1 - t * .55) + tip * t * .55 + V3(0, -.002 - .0014 * (i % 2), 0); ang = np.radians(np.interp(t, [0, .5, 1], [52, 32, 14])); l = primL * np.interp(t, [0, .5, .8, 1], [.70, .95, 1, .90]); P.append(blade(p, p + V3(sd * np.cos(ang) * l, -.004, -np.sin(ang) * l), pw * (1 - .25 * t), up, M, sag=.012, bone=f'Wing.{S}.T', keep=2 if i % 2 == 0 else 1, share=1.2))
        if coverts:
            for r_, (fr, ll, y) in enumerate(((.0, .48, .006), (.28, .30, .011))):
                for i in range(secN):
                    t = (i + .5 * r_) / (secN - 1); 
                    if t > 1: continue
                    p = U * (1 - t) + W * t + V3(sd * .005, y, .008 - .0 * fr); P.append(blade(p, p + V3(sd * secL * ll * (.4 + .3 * t), -y * .6, -secL * ll * .85), sw * .95, up, cov, n=4, bone=f'Wing.{S}.U', keep=0))
                for i in range(primN - 1):
                    t = i / (primN - 1); p = W * (1 - t * .5) + tip * t * .5 + V3(0, y * .8, .004); ang = np.radians(np.interp(t, [0, .5, 1], [52, 32, 14])); l = primL * ll * .75; P.append(blade(p, p + V3(sd * np.cos(ang) * l, -y * .5, -np.sin(ang) * l), pw * .9, up, cov, n=4, bone=f'Wing.{S}.T', keep=0))
        # a whole-wing plate for the lowest levels
        G = np.array([[U + V3(-sd * .01, 0, .02), U + V3(0, 0, -secL * .9)], [W + V3(0, 0, .015), W + V3(sd * .06, 0, -secL)], ]); LOW.append(sheet(G, .004, M, bone=f'Wing.{S}.U')); G = np.array([[W + V3(0, 0, .015), W + V3(sd * .06, 0, -secL)], [tip * .6 + W * .4, tip + V3(-sd * primL * .1, 0, -primL * .55)], [tip + V3(sd * primL * .3, 0, -.02), tip + V3(sd * primL * .3, 0, -.05)]]); LOW.append(sheet(G, .004, M, bone=f'Wing.{S}.T'))


V3 = lambda *a: np.array(a, float)
LOW = []


def fold(rig, clips, dx, dy, dz=0, yaw=84, roll=-55, hand=-25):
    """today's folded wings tilt outer edge up, which shows as soon as the feathers are real: lay them along the flanks"""
    for sd, S in ((1, 'L'), (-1, 'R')): rig.pose(clips, f'Wing.{S}.U', [((0, 1, 0), sd * yaw), ((0, 0, 1), sd * roll)], V3(sd * dx, dy, dz)); rig.pose(clips, f'Wing.{S}.T', [((0, 1, 0), sd * hand)])


def smallbird(name, plum, M, cov, bill, leg, eye, bill_len, chest=1.0, head=1.0, tailmat=None, ruff=False):
    LOW.clear(); rig = Rig(f'{OLD}/creatures/{name}/{name}.glb'); h = dict(zip(rig.names, rig.head)); P = []; B = Body()
    B.ell((0, .235, -.02), (.090, .092, .185), k=.05, y=(0, 1, 0), x=(1, 0, 0)).ell((0, .245, .09), (.088 * chest, .095 * chest, .10), k=.05).cone((0, .25, -.10), (0, .238, -.24), .066, .030, k=.05, sq=1.0).cone((0, .27, .13), (0, .372, .225), .066 * chest, .043 * head, k=.045).ell((0, .392, .262), (.041 * head, .043 * head, .053 * head), k=.02)
    n = len(B.q); B.cone((.05, .19, -.02), (.05, .10, -.015), .034, .016, k=.03); B.mirror(n); V, F = B.mesh(.0035, 3000, .0015, 45); T_ = np.stack([0 * V[:, 0], -.25 - .5 * ss(.12, .2, V[:, 2]) - .8 * ss(.2, .12, V[:, 1]), -1 + .3 * ss(.12, .2, V[:, 2])], 1)
    body = plumage(plum, .017, .45 if name == 'crow' else .75, .5 if name == 'crow' else .1); P.append(Part(V, F, body, flow=nz(T_), bone=['Spine', 'Neck', 'Head', 'Tail', 'Leg.L', 'Leg.R']))
    P.append(ball((surf(V, .400, .283, .008), .400, .283), (.0045, .0085, .0085), eye, bone='Head', keep=1)); P.append(ball((surf(V, .400, .283, .008, -1), .400, .283), (.0045, .0085, .0085), eye, bone='Head', keep=1))
    z = .300; k = bill_len; w = .017 if name == 'crow' else .010; P.append(tube([(0, .393, z), (0, .394, z + k * .5), (0, .380, z + k)], [w * 1.05, w * .8, .0018], bill, sides=8, n=8, squash=1.15, bone='Head')); P.append(tube([(0, .383, z), (0, .380, z + k * .5), (0, .377, z + k * .88)], [w * .75, w * .5, .0015], bill, sides=7, n=5, bone='Head', keep=1))
    if ruff:
        R = np.random.default_rng(4)
        for i in range(16): a = R.uniform(-1.1, 1.1); y = R.uniform(.29, .36); p = V3(np.sin(a) * .045, y, .17 + np.cos(a) * .045 + (y - .3) * .75); P.append(blade(p, p + V3(np.sin(a) * .018, -.045, .010), .008, V3(np.sin(a), .2, np.cos(a)), cov, n=4, bone='Neck', keep=0))
        P.append(tube([(0, .404, .292), (0, .403, .318), (0, .397, .335)], [.012, .010, .003], body, sides=6, n=4, squash=.6, bone='Head', keep=0))
    for i in range(10): t = (i - 4.5) / 4.5; a = t * .26; p = V3(t * .022, .238 - abs(t) * .004 - .001 * (i % 2), -.205); l = .25 - .025 * t * t; P.append(blade(p, p + V3(np.sin(a) * l, -.035, -np.cos(a) * l), .020, (0, 1, 0), tailmat or M, sag=.01, bone='Tail', keep=2 if i % 2 else 1, share=1.2))
    LOW.append(sheet(np.array([[(-.03, .238, -.18), (.03, .238, -.18)], [(-.085, .20, -.45), (.085, .20, -.45)]]), .004, tailmat or M, bone='Tail'))
    wings(P, h, M, 9, 8, .235, .155, .017, .021, None, cov, body, (.36, -.01), thick=.017); W = {}
    for sd, S in ((1, 'L'), (-1, 'R')):
        x = sd * .05; b = f'Leg.{S}'; P.append(tube([(x, .115, -.015), (x, .06, -.004), (x, .012, .004)], [.009, .0065, .008], leg, sides=7, n=6, lump=.12, bone=b)); W[b] = ((x, .15, -.02), (x, .01, .0), .015)
        for a, l in ((0, .058), (.55, .050), (-.55, .050), (np.pi, .040)): d = V3(np.sin(a), 0, np.cos(a)); q = V3(x, .009, .004); P.append(tube([q, q + d * l * .5 + V3(0, .001, 0), q + d * l + V3(0, -.003, 0)], [.0065, .0052, .003], leg, sides=5, n=4, lump=.12, bone=b, keep=1)); P.append(tube([q + d * l, q + d * (l + .010) + V3(0, .002, 0), q + d * (l + .018) + V3(0, -.007, 0)], [.0032, .0025, .0004], 'hoof', sides=4, n=4, prism=False, bone=b, keep=0))
        LOW.append(tube([(x, .008, -.02), (x, .008, .05)], [.012, .010], leg, sides=4, prism=False, bone=b))
    W.update({'Spine': ((0, .235, -.17), (0, .25, .10), .06), 'Neck': ((0, .28, .155), (0, .36, .215), .035), 'Head': ((0, .39, .245), (0, .38, .36), .025), 'Tail': ((0, .238, -.22), (0, .2, -.45), .0)}); pts = rig.weights({**W, **{f'Wing.{s}.{k}': (tuple(h[f'Wing.{s}.{k}']),) * 2 for s in 'LR' for k in 'UT'}})
    fold(rig, ('Idle', 'Walk', 'Run'), .022, -.040, .05)
    build(name, P, (6800, 2400, 700, 200), 1024, rig, pts, low=list(LOW), sub='creatures', ao_dist=.12)


def crow():
    pl = lambda P, N, n: mix(mix(hx('#121319'), hx('#23262f'), n * 1.2 - .1), hx('#2b3350'), ss(.45, .8, noise(P, 11, 3, 6)) * .5 * ss(-.2, .6, N[:, 1]))
    smallbird('crow', pl, feather('#23252e', '#0c0d11', sheen='#2a3456'), feather('#262833', '#101116', sheen='#33386a'), horn_('#101013', '#2a2a2e'), lambda c: dict(c=hx('#1b1918') * (.7 + .7 * noise(c.P.astype(float), 130, 2, 3)[:, None]), h=np.sin(c.attr[:, 0] * 90) * .0005, r=.6), eye_('#0d0806', .05), .082, ruff=False)
def dove():
    pl = lambda P, N, n: mix(mix(mix(hx('#7f8894'), hx('#a3abb5'), n * 1.2 - .1), hx('#4f6a62'), ss(.27, .31, P[:, 1]) * ss(.38, .35, P[:, 1]) * ss(.11, .16, P[:, 2]) * ss(.2, .8, noise(P, 25, 2, 6)) * 1.3), hx('#a98f98'), ss(.02, .10, P[:, 2]) * ss(.29, .23, P[:, 1]) * .6)
    smallbird('dove', pl, feather('#8d96a1', '#5f6873', tip='#2c3036'), feather('#a2abb5', '#7c8591', bar=('#33373e', .62, .85)), horn_('#4a4442', '#7b7069'), lambda c: dict(c=hx('#8a5650') * (.7 + .6 * noise(c.P.astype(float), 130, 2, 3)[:, None]), h=np.sin(c.attr[:, 0] * 90) * .0005, r=.6), eye_('#c0581c', .06), .045, chest=1.06, head=.88, tailmat=feather('#8791a0', '#69727e', bar=('#24272d', .80, .93)))


def heron():
    LOW.clear(); name = 'heron'; rig = Rig(f'{OLD}/creatures/{name}/{name}.glb'); h = dict(zip(rig.names, rig.head)); P = []; B = Body()
    B.ell((0, .81, -.04), (.082, .115, .25), k=.06).ell((0, .84, .10), (.080, .115, .12), k=.05).cone((0, .82, -.18), (0, .785, -.33), .06, .025, k=.05); B.chain([(0, .85, .15), (0, .955, .245), (0, 1.05, .245), (0, 1.14, .215), (0, 1.225, .26), (0, 1.275, .325)], [.058, .036, .030, .028, .028, .030], k=.03).ell((0, 1.292, .365), (.031, .035, .062), k=.02).cone((0, 1.29, .39), (0, 1.281, .43), .022, .015, k=.015)
    n = len(B.q); B.cone((.055, .75, -.09), (.06, .56, -.10), .052, .022, k=.04); B.mirror(n); V, F = B.mesh(.0045, 4200, .0015, 40)
    def pl(P, N, n):
        x, y, z = P.T; c = mix(hx('#74808b'), hx('#9aa5ae'), n * 1.2 - .1); nk = ss(.88, .95, y); c = mix(c, hx('#d9d8d2'), nk); fr = ss(.022, .008, np.abs(x)) * ss(.0, .5, N[:, 2]) * ss(1.2, 1.12, y) * ss(.78, .86, y); c = mix(c, hx('#25282d'), fr * ss(.45, .6, noise(P * [1, .5, 1], 60, 2, 4)) * nk); c = mix(c, hx('#ece9e0'), ss(1.24, 1.27, y)); c = mix(c, hx('#16181c'), ss(1.296, 1.305, y) * ss(.42, .39, z)); c = mix(c, hx('#e4e2da'), ss(.70, .60, y) * .6); return mix(c, hx('#22252b'), ss(.055, .075, np.abs(x)) * ss(.10, .13, z) * ss(.80, .86, y) * .8)
    m = plumage(pl, .024); x, y, z = V.T; fl = np.where((y > .88)[:, None], V3(0, -1, -.1), V3(0, -.3, -1)); fl = np.where((y < .72)[:, None], V3(0, -1, 0), fl); P.append(Part(V, F, m, flow=nz(fl), bone=['Spine', 'Neck.1', 'Neck.2', 'Head', 'Tail', 'Leg.L.U', 'Leg.R.U']))
    for s in (1, -1): P.append(ball((surf(V, 1.298, .392, .008, s), 1.298, .392), (.004, .008, .008), lambda c: dict(c=mix(hx('#0b0806'), hx('#e0b52c'), ss(.0035, .0045, np.hypot(c.P[:, 1] - 1.298, c.P[:, 2] - .392))), h=0, r=.06), bone='Head', keep=1))
    bl = lambda c: dict(c=mix(hx('#b08a45'), hx('#5f4c2c'), c.attr[:, 0] + (noise(c.P.astype(float), 40, 3, 2) - .5) * .5), h=0, r=.42); P.append(tube([(0, 1.290, .405), (0, 1.278, .52), (0, 1.255, .625)], [.0165, .0105, .0015], bl, sides=8, n=7, squash=1.1, bone='Head')); P.append(tube([(0, 1.278, .405), (0, 1.268, .51), (0, 1.253, .615)], [.012, .008, .0012], bl, sides=7, n=5, bone='Head', keep=1))
    bk = feather('#24272d', '#121317')
    for s in (1, -1): P.append(blade((s * .012, 1.318, .36), (s * .03, 1.285, .13), .007, (0, 1, .1), bk, sag=.03, n=7, bone='Head', keep=2)); 
    R = np.random.default_rng(2); gp = feather('#aab3bb', '#8b959e')
    for i in range(16): xx = R.uniform(-.035, .035); p = V3(xx, .93 - abs(xx) * .4 + R.uniform(-.02, .02), .20 + R.uniform(-.015, .01)); P.append(blade(p, p + V3(xx * .4, -.13 - R.uniform(0, .06), .015), .009, (0, .3, 1), feather('#cfd3d4', '#a7aeb3'), n=5, bone='Spine', keep=0))
    for i in range(12): xx = R.uniform(-.06, .06); p = V3(xx, .915 - abs(xx) * .5, R.uniform(-.12, .02)); P.append(blade(p, p + V3(xx * .5, -.06, -.24 - R.uniform(0, .08)), .012, (0, 1, 0), gp, n=6, bone='Spine', keep=1 if i % 2 else 0))
    fm = feather('#4a525c', '#2c3138')
    for i in range(8): t = (i - 3.5) / 3.5; p = V3(t * .02, .80 - .001 * (i % 2), -.29); P.append(blade(p, p + V3(t * .06, -.07, -.20), .026, (0, 1, 0), feather('#7b858f', '#5d6670'), bone='Tail', keep=2 if i % 2 else 1))
    LOW.append(sheet(np.array([[(-.03, .80, -.27), (.03, .80, -.27)], [(-.08, .73, -.49), (.08, .73, -.49)]]), .005, fm, bone='Tail')); wings(P, h, fm, 10, 11, .36, .25, .026, .030, None, feather('#97a2ac', '#79848e'), m, (.68, -.03), thick=.026); W = {}
    lg = lambda c: dict(c=mix(hx('#5f5b35'), hx('#8c8450'), noise(c.P.astype(float), 50, 3, 3)), h=np.sin(c.P[:, 1] * 700) * .0006, r=.6)
    for sd, S in ((1, 'L'), (-1, 'R')):
        x = sd * .06; P.append(tube([(x, .60, -.10), (x, .42, -.102)], [.014, .011], lg, sides=7, n=4, bone=f'Leg.{S}.U')); P.append(ball((x, .402, -.10), (.015, .020, .016), lg, res=1, bone=f'Leg.{S}.L', keep=2)); P.append(tube([(x, .40, -.10), (x, .2, -.092), (x, .014, -.08)], [.011, .0095, .011], lg, sides=7, n=5, bone=f'Leg.{S}.L'))
        for a, l in ((0, .12), (.5, .105), (-.5, .105), (np.pi, .07)): d = V3(np.sin(a), 0, np.cos(a)); q = V3(x, .012, -.08); P.append(tube([q, q + d * l * .5 + V3(0, .001, 0), q + d * l + V3(0, -.008, 0)], [.009, .007, .002], lg, sides=5, n=4, bone=f'Leg.{S}.L', keep=2 if abs(a) < 3 else 1))
        W[f'Leg.{S}.U'] = ((x, .70, -.1), (x, .42, -.1), .03); W[f'Leg.{S}.L'] = ((x, .39, -.1), (x, .01, -.08))
        LOW.append(tube([(x, .60, -.1), (x, .40, -.1), (x, 0, -.08)], [.018, .015, .017], lg, sides=4, n=3, prism=False, bone=[f'Leg.{S}.U', f'Leg.{S}.L']))
    W.update({'Spine': ((0, .8, -.2), (0, .84, .1), .06), 'Neck.1': ((0, .86, .17), (0, 1.02, .25), .03), 'Neck.2': ((0, 1.05, .245), (0, 1.24, .28), .025), 'Head': ((0, 1.28, .335), (0, 1.27, .6), .02), 'Tail': ((0, .8, -.29), (0, .73, -.5))}); pts = rig.weights({**W, **{f'Wing.{s}.{k}': (tuple(h[f'Wing.{s}.{k}']),) * 2 for s in 'LR' for k in 'UT'}}); fold(rig, ('Idle', 'Walk'), .012, -.05, .08); build(name, P, (9800, 3200, 950, 280), 1024, rig, pts, low=list(LOW), sub='creatures', ao_dist=.2)


ALL = dict(crow=crow, dove=dove, heron=heron)
if __name__ == '__main__':
    for a in sys.argv[1:] or ALL: ALL[a]()
