"""Deer (hind) and stag on today's deer rig."""
import numpy as np
from kit import *
from mats import *

# joints from today's rig, glTF axes
FL, HL = 0.1, 0.1
B = Body()
# trunk: ribcage, belly tuck, loin, haunch, withers
B.ell((0, 0.93, 0.16), (0.150, 0.205, 0.30), k=.08).ell((0, 0.90, -0.10), (0.158, 0.185, 0.27), k=.10).ell((0, 0.945, -0.33), (0.138, 0.175, 0.20), k=.10)
B.ell((0, 0.96, 0.27), (0.12, 0.17, 0.17), k=.08).ell((0, 0.80, 0.34), (0.085, 0.12, 0.12), k=.08)
B.chain([(0, 1.09, 0.22), (0, 1.065, -0.05), (0, 1.085, -0.32), (0, 1.02, -0.47)], [.04, .035, .045, .04], k=.07)
# neck: deep at the chest, slim at the poll, with throat line
B.chain([(0, 0.97, 0.30), (0, 1.13, 0.45), (0, 1.30, 0.58)], [.125, .083, .062], k=.08, sq=1.0).cone((0, 0.88, 0.40), (0, 1.22, 0.585), .065, .038, k=.06)
# head: skull, brow, muzzle, jaw
B.ell((0, 1.355, 0.64), (.058, .062, .08), k=.05).cone((0, 1.345, 0.68), (0, 1.275, 0.86), .050, .031, k=.05).cone((0, 1.30, 0.66), (0, 1.25, 0.84), .036, .022, k=.03).ell((0, 1.262, 0.872), (.033, .028, .026), k=.02)
n = len(B.q)
B.ell((.043, 1.35, 0.655), (.022, .035, .04), k=.03).ell((.040, 1.375, 0.70), (.017, .013, .026), k=.02)       # cheek, brow ridge
# shoulder and foreleg
B.ell((.115, 0.90, 0.27), (.055, .165, .105), k=.06, y=(0, 1, -.35)).cone((.108, 0.80, 0.31), (.1, 0.62, 0.285), .066, .043, k=.05).cone((.1, 0.62, 0.285), (.1, 0.475, 0.265), .042, .029, k=.03)
B.ell((.1, 0.455, 0.268), (.027, .037, .030), k=.02).cone((.1, 0.44, 0.266), (.1, 0.15, 0.286), .0185, .0165, k=.015).cone((.1, 0.44, 0.250), (.1, 0.16, 0.268), .010, .009, k=.012).ell((.1, 0.135, 0.288), (.022, .024, .025), k=.015).cone((.1, 0.125, 0.29), (.1, 0.06, 0.312), .0185, .021, k=.012)
# haunch and hind leg
B.ell((.112, 0.87, -0.33), (.066, .195, .155), k=.06, y=(0, 1, .25)).cone((.112, 0.80, -0.30), (.105, 0.60, -0.355), .088, .046, k=.06).cone((.108, 0.80, -0.42), (.103, 0.56, -0.41), .055, .030, k=.06)
B.cone((.103, 0.60, -0.36), (.1, 0.475, -0.425), .043, .027, k=.03).ell((.1, 0.465, -0.43), (.024, .036, .032), k=.02).cone((.1, 0.44, -0.425), (.1, 0.15, -0.325), .0205, .0175, k=.015).cone((.1, 0.45, -0.442), (.1, 0.16, -0.345), .010, .009, k=.012).ell((.1, 0.135, -0.32), (.022, .024, .026), k=.015).cone((.1, 0.125, -0.317), (.1, 0.06, -0.295), .0185, .021, k=.012)
B.mirror(n)
# eye sockets
B.cone((0, 1.0, -0.475), (0, 0.90, -0.525), .030, .022, k=.03)


def coat(stag):
    def col(P, N, n):
        x, y, z = P.T; back = ss(0.93, 1.1, y) * ss(0.45, 0.2, z); c = mix(hx('#775540'), hx('#8f6f50'), n); c = mix(c, hx('#5d3f28'), back * 0.6)
        belly = ss(-0.25, -0.75, N[:, 1]) * ss(0.62, 0.70, y) + ss(.05, -.02, np.abs(x) - .06) * ss(-.1, -.5, N[:, 1]) * ss(.6, .7, y); c = mix(c, hx('#d8c5a0'), belly * 0.85)
        leg = ss(0.62, 0.40, y); c = mix(c, hx('#5f452f'), leg * 0.75); c = mix(c, hx('#c4ab84'), leg * ss(0.0, -0.8, N[:, 0] * np.sign(x)) * .5)
        rump = ss(.17, .10, np.sqrt((x * .95) ** 2 + ((y - .92) * .8) ** 2 + ((z + .53) * 1.05) ** 2) + (n - .5) * .05); c = mix(c, hx('#ece2cb'), rump); tail = ss(-.495, -.51, z) * ss(1.02, .99, y); c = mix(c, hx('#7a5334'), tail * ss(-.2, -.7, N[:, 2]) * .7)
        nk = ss(.35, .55, z) * ss(1.0, 1.1, y); thr = nk * ss(.0, .7, N[:, 2]) * ss(1.32, 1.2, y); c = mix(c, hx('#cdb68f'), thr * .6)
        if stag: c = mix(c, hx('#4d3522'), nk * .55 * ss(1.38, 1.28, y))
        hd = ss(.62, .68, z); c = mix(c, hx('#7b563a'), hd * .5); mz = ss(.815, .85, z) * hd; c = mix(c, hx('#3a2a20'), mz * .75); c = mix(c, hx('#e4d6b8'), ss(1.262, 1.245, y) * ss(.70, .78, z) * .9)
        ey = np.linalg.norm(np.stack([np.abs(x) - .056, y - 1.352, z - .70], 1), axis=1); c = mix(c, hx('#dcc9a4'), ss(.036, .024, ey) * .55); c = mix(c, hx('#1d1410'), ss(.023, .017, ey)); return c
    return col


def flowf(V, k=1):
    x, y, z = V.T; f = np.stack([0 * x, -0.45 + 0 * x, -1 + 0 * x], 1); leg = ss(.80, .62, y)[:, None]; f = f * (1 - leg) + np.array([0, -1, -.1]) * leg
    nk = (ss(.32, .45, z) * ss(.95, 1.05, y))[:, None]; f = f * (1 - nk) + np.array([0, -.75, -.65]) * nk; hd = ss(.62, .68, z)[:, None]; f = f * (1 - hd) + np.array([0, .35, -.9]) * hd; return nz(f)


def ear(s):
    base, tip = np.array([.046, 1.385, .615]), np.array([.150, 1.515, .585]); a = spline([base, (base + tip) / 2 + [.012, .0, .01], tip], 9); w = [.014, .028, .036, .038, .036, .031, .023, .013, .002]; f = nz([.25, .1, 1]); sd = nz(np.cross(nz(tip - base), f)); G = []
    for p, r in zip(a, w): t = np.linspace(-1, 1, 7); G.append([p + sd * r * u + f * r * 1.0 * (u * u - .3) for u in t])
    G = np.array(G); G[..., 0] *= s
    inner = fur(lambda P, N, n: mix(hx('#7b563a'), hx('#e2d3b6'), ss(.1, .5, N[:, 2])), length=.02); return sheet(G, .005, inner, bone='Ear.L' if s > 0 else 'Ear.R', share=2, name='ear')


def hoofs():
    P = []
    for x in (.1, -.1):
        for z, fr in ((.300, 'F'), (-.300, 'H')):
            b = f"Leg.{fr}{'L' if x > 0 else 'R'}.L"
            for s in (-1, 1):
                c = x + s * .0125; r = []
                for y, zz, hw, hl in ((.066, .008, .011, .021), (.03, .014, .0125, .028), (.0, .020, .0135, .034)): r.append([(c + s * .001 + hw * np.cos(t) * (1 - .35 * max(0, np.sin(t))), y, z + zz + hl * np.sin(t)) for t in np.linspace(0, 2 * np.pi, 9)[:-1]])
                P.append(loft(r, 'hoof', bone=b, crease=60, keep=1, name='hoof'))
            P.append(ball((x, .115, z - .026 + (.01 if fr == 'F' else -.0)), (.012, .014, .010), 'hoof', res=1, bone=b, keep=0))
    return P


def legs_lo():
    """prisms that stand in for the thin shins at the lowest two levels"""
    P = []
    for s in (1, -1):
        for f, pts in (('F', [(.1, .60, .28), (.1, .45, .266), (.1, .14, .287), (.1, .0, .315)]), ('H', [(.1, .62, -.36), (.1, .46, -.43), (.1, .14, -.32), (.1, .0, -.285)])):
            P.append(tube([(s * x, y, z) for x, y, z in pts], [.045, .031, .025, .03], None, sides=4, n=4, prism=False, bone=[f"Leg.{f}{'L' if s > 0 else 'R'}.U", f"Leg.{f}{'L' if s > 0 else 'R'}.L"]))
    return P


def antlers():
    P = []
    for s in (1, -1):
        m = lambda pts: [(s * x, y, z) for x, y, z in pts]; main = [(.03, 1.40, .625), (.10, 1.53, .57), (.23, 1.68, .50), (.27, 1.86, .50), (.20, 2.02, .56)]; h = horn_('#4a3727', '#cbb48c'); kw = dict(bone='Head', keep=3)
        P.append(tube(m(main), [.021, .017, .015, .012, .004], h, sides=9, n=18, lump=.10, seed=3, **kw))
        for a in ([(.045, 1.43, .615), (.07, 1.45, .70), (.075, 1.53, .775)], [(.12, 1.56, .56), (.17, 1.59, .64), (.18, 1.68, .69)], [(.255, 1.75, .50), (.34, 1.80, .55), (.37, 1.90, .56)], [(.265, 1.88, .505), (.31, 1.96, .46), (.32, 2.06, .45)]): P.append(tube(m(a), [.013, .010, .003], h, sides=7, n=9, lump=.1, seed=5, **{**kw, 'keep': 2}))
        P.append(lathe([(.019, 0), (.028, .006), (.026, .016), (.018, .02)], h, sides=9, p=(s * .032, 1.395, .625), bone='Head', keep=0, wob=.15))
    return P


TAILS = {'Spine': ((0, .93, -.36), (0, .93, .28), .10), 'Neck': ((0, .97, .33), (0, 1.29, .58), .05), 'Head': ((0, 1.34, .63), (0, 1.26, .87), .03), 'Ear.L': ((.06, 1.41, .61), (.15, 1.5, .59)), 'Ear.R': ((-.06, 1.41, .61), (-.15, 1.5, .59)), 'Tail': ((0, .975, -.49), (0, .89, -.53), 0)}
for k, z, zk, zf in (('FL', .3, .26, .3), ('FR', .3, .26, .3), ('HL', -.32, -.42, -.30), ('HR', -.32, -.42, -.30)):
    s = 1 if k[1] == 'L' else -1; TAILS[f'Leg.{k}.U'] = ((s * .1, .78, z), (s * .1, .47, zk), .035); TAILS[f'Leg.{k}.L'] = ((s * .1, .45, zk), (s * .1, .04, zf), .0)


def make(stag):
    V, F = B.mesh(.0055, 9200 if not stag else 9200); b = Part(V, F, fur(coat(stag), 620, .03, shag=.8), name='body', flow=flowf(V), share=1, bone=[k for k in TAILS if 'Ear' not in k]); low = []
    P = [b, ear(1), ear(-1)] + hoofs(); 
    for s in (1, -1): P.append(ball((surf(V, 1.353, .700, side=s) - s * .008, 1.353, .700), (.0125, .0125, .0155), eye_(), bone='Head', keep=1))
    P.append(ball((0, 1.268, .884), (.022, .016, .014), 'nose', bone='Head', keep=1)); 
    if stag: P += antlers()
    for q in legs_lo(): q.mat = b.mat; q.keep = 3; q.only = True; low.append(q)
    rig = Rig(OLD + '/creatures/deer/deer.glb')
    build('deer-stag' if stag else 'deer', P, (11000, 3600, 1100, 300) if not stag else (13500, 4400, 1500, 420), 2048, rig, rig.weights(TAILS), low=low, sub='creatures', ao_dist=.35)


if __name__ == '__main__':
    import sys
    make(False)
    if 'stag' in sys.argv: make(True)
