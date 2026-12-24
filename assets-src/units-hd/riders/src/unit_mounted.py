"""Mounted Samurai: black laced armour with gilt rims, crescent helmet, red face mask, drawn katana, back banner; a bay horse."""
from samurai import *
from human import *
from armour import *
import numpy as np
MODEL = 'mounted-samurai'; OLD = '/mnt/project-files/assets-src/grubcraft/ember/mounted-samurai/mounted-samurai.glb'; COAT = 'bay'; HORSE_SHARE = 1088; TACK = dict()
FIX = ['rear:Ride_Rear:Ride_Idle']
CFG = dict(plate=(.055, .048, .046), helm=(.050, .045, .046), cloth=(.30, .045, .038), trous=(.42, .39, .33), wrap=(.060, .058, .066), sock=(.74, .70, .60))


def skirt_rider(man, paint, n=5):
    """tassets for the saddle: front and side panels lie on the thighs, the rear ones spread over the horse's back"""
    ps = skirt(man, paint, n=n, panels=8)
    for p in ps:
        k = int(p.name[-1]); a0 = (2 * np.pi * (k + .5) / 8 + np.pi) % (2 * np.pi) - np.pi; f0 = p.f; back = smooth(1.45, 2.3, abs(a0)); j = 'UpperLeg.' + ('L' if a0 > 0 else 'R')
        if back > 0:
            piv = np.array([np.sin(a0) * .19, .985, .035 + np.cos(a0) * .17]); ax = np.array([np.cos(a0), 0, -np.sin(a0)]); th = np.radians(-(30 + 14 * back)); K = np.array([[0, -ax[2], ax[1]], [ax[2], 0, -ax[0]], [-ax[1], ax[0], 0]]); R = np.eye(3) + np.sin(th) * K + (1 - np.cos(th)) * K @ K
            p.f = (lambda u, v, f0=f0, R=R, piv=piv: (f0(u, v) - piv) @ R.T + piv); p.bind = rigid('Hips'); p.core = (0, .6, .035)
    return ps


def body_parts(m, v, mask=True):
    out = []; hd = (m.headw > .5) & (m.V[:, 1] < 1.735 + (0 if mask else .07)); out.append(MeshPart('head', m.submesh(hd, (0., 0., -.007, -.012) if mask else 0., (1900, 800, 220, 36)), m.skinw(m.headw > .3), p_skin(m, eye=True, brow=.95, beard=0. if mask else .6, stubble=.55), dens=1.4)); out += eyes(m)
    for s, sx in (('L', 1), ('R', -1)): out.append(MeshPart('hand' + s, m.submesh((m.arm > .5) & (m.V[:, 0] * sx > .535), 0., (1150, 460, 90, 16)), m.skinw((m.arm > .5) & (m.V[:, 0] * sx > .5), k=4), p_skin(m, tan=(.90, .84, .77)), dens=.95))
    cl = p_plain(lambda c: M.cloth(c, v['cloth']), dust=.2); tr = p_plain(lambda c: M.cloth(c, v['trous'], size=.10), mud=.35, y0=.40, y1=.75, dust=.3)
    sh = (m.leg < .5) & (m.headw < .75) & (np.abs(m.V[:, 0]) < .195) & (m.V[:, 1] > 1.21); out.append(MeshPart('shirt', m.submesh(sh, (.011, .009, -.012, -.022), (700, 330, 90, 20)), m.skinw(m.headw < .9), cl, dens=.5))
    hp = (m.V[:, 1] > .74) & (m.V[:, 1] < 1.02) & (m.arm < .2); out.append(MeshPart('hips', m.submesh(hp, .006, (420, 220, 60, None)), m.skinw(m.arm < .2), tr, dens=.4))
    for s in 'LR': out.append(m.sleeve(s, cl, r0=.090, r1=.046, grow=.09)); out.append(m.trousers(s, tr, r0=.107)); out.append(m.shin(s, p_plain(lambda c: M.cloth(c, v['wrap'], weave='Fabric045', size=.12, rot=True), mud=.6, y0=.02, y1=.40), roll=.0035, dens=.7, lods=((15, 9), (10, 5), (6, 3), None if mask else (4, 3))))
    return out + collar(m, p_plain(lambda c: M.cloth(c, (.70, .66, .57), weave='Fabric045', size=.1), dust=.15))


def parts():
    v = CFG; m = Man('A', skin_image(VAR['A']['skin'])); out = body_parts(m, v); lam = lambda n, **k: p_lames(n, v['plate'], LACE, trim=True, **k)
    out += cuirass(m, lam(7, pair=.058)); out += straps(m, p_lac(v['plate'], .5, ()))
    out.append(m.shell('obi', (1.040, .972), (1.9 - 2 * np.pi, 1.9), lambda u, w: .031 + .004 * np.sin(np.pi * w), blend('Hips', 'Abdomen', .93, 1.0), p_plain(lambda c: obi(c, v)), [29, 17, 9, None], [4, 3, 2, None], back=0, wrap=True, dens=.8, blur=(5, 4)))
    out += skirt_rider(m, lam(5, mud=.1)); out += haidate(m, lam(3)); out += sode(m, lam(6), n=6, L_=.246); out += kote(m, v['plate'], LACE, trim=True); out += suneate(m, (.050, .046, .046), LACE, trim=True, y=(.462, .115), knee=0, mud=.4); out += feet(m, v['sock'])
    out += kabuto(m, v['helm'], lam(5, pair=.045), trim=True); out += crest('crescent'); out += menpo(m, (.40, .045, .035), lam(3, pair=.04), stache=(.72, .70, .66))
    y = 1.655; out.append(ribbon_cord('chincord', [(-.108, y, .062), (-.094, 1.595, .072), (-.064, 1.538, .112), (0, 1.520, .150), (.064, 1.538, .112), (.094, 1.595, .072), (.108, y, .062)], .0042, rigid('Head')))
    out += katana((-.669, 1.434, -.064), (.259, -.006, .966), (0, 1, 0), 'Wrist.R', pre='k', dens=1.1)
    out += katana((.267, .855, -.225), (.170, -.10, -.98), (0, 1, 0), 'Hips', blade=False, scab=True, length=.70, pre='s', grip=(-.30, -.27))[2:]
    return out + banner(flag(VAR['A']), x0=0., x1=.285, y0=2.60, y1=2.06, key=6)


def gear(H): return []
