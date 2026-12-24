"""Yari ashigaru: three variants for the game rig, built from the shared body and armour. A = black hat with gilt rim, black
laced armour, indigo cloth, off-white leg wraps and the 4.5 m spear on the old model's line."""
import numpy as np
import mats as M
from mats import L, over, tint, N
from core import MeshPart
from human import Man, eyes, p_skin, p_plain, banner, katana, rigid
from armour import *
from samurai import skin_image, flag, obi, LACE

FL = '/mnt/project-files/assets-src/grubcraft/fight-library/ember-men/ember-men-'
MODEL = 'yari-ashigaru'; OLD = '/mnt/project-files/assets-src/grubcraft/yari-ashigaru/yari-ashigaru.glb'
import rig
CLIPS = [(p, n) for p in (FL + 'moves-2.glb', FL + 'spear-3.glb', FL + 'reactions-1.glb') for n in rig.clip_names(p) if 'Katana' not in n]
VAR = {
    'A': dict(skin='young_asian_male/young_lightskinned_male_diffuse3.png', plate=(.060, .053, .052), hat=(.050, .044, .043), cloth=(.055, .085, .190), trous=(.050, .072, .150), wrap=(.66, .61, .50), beard=0., lame=True, R=.292, H=.125, pointy=1.25, kind='su', key=3),
    'B': dict(skin='middleage_asian_male/middleage_lightskinned_male_diffuse2.png', plate=(.085, .060, .048), hat=(.075, .052, .042), cloth=(.085, .110, .175), trous=(.23, .20, .155), wrap=(.10, .11, .15), beard=.9, lame=True, R=.272, H=.150, pointy=1.05, kind='su', key=4),
    'C': dict(skin='old_asian_male/old_lightskinned_male_diffuse2.png', plate=(.052, .052, .058), hat=(.048, .046, .050), cloth=(.060, .070, .115), trous=(.055, .075, .145), wrap=(.60, .56, .47), beard=.6, lame=False, R=.300, H=.105, pointy=1.5, kind='su', key=5),
}


def p_okegawa(col):
    """riveted plate cuirass: wide flat bands, a line of rivets on each, team lacing only at the skirt"""
    def ex(c, l):
        n = 5; f = c.V * n % 1; rowh = c.hm / n; l['a'] *= (1 - .6 * smooth(.004, 0, np.minimum(f, 1 - f) * rowh))[..., None]; x = np.abs((c.X / .052) % 1 - .5) * .052; d = np.hypot(x, (f - .5) * rowh * 0 + (f - .82) * rowh); g = M.iron(c, a=(.30, .28, .25)); g['h'] = l['h'] + .0018 * np.sqrt(np.clip(1 - (d / .0045) ** 2, 0, 1)); return over(l, g, smooth(.0045, .0036, d))
    def paint(c):
        l = p_lac(col, .55, ('v0',), extra=ex, dust=.28)(c); k = M.mon(c, c.wm * .5, c.hm * .30, .062) * (np.abs(c.U - .5) < .2); return over(l, M.gold(c), k * .9)
    return paint


def parts(vid):
    v = VAR[vid]; m = Man(vid, skin_image(v['skin'])); out = []
    hd = (m.headw > .5) & (m.V[:, 1] < 1.80); out.append(MeshPart('head', m.submesh(hd, 0., (2100, 850, 240, 40)), m.skinw(m.headw > .3), p_skin(m, eye=True, brow=.95, beard=v['beard'], stubble=.5), dens=1.6)); out += eyes(m)
    for s, sx in (('L', 1), ('R', -1)): out.append(MeshPart('hand' + s, m.submesh((m.arm > .5) & (m.V[:, 0] * sx > .535), 0., (1150, 460, 90, 16)), m.skinw((m.arm > .5) & (m.V[:, 0] * sx > .5), k=4), p_skin(m, tan=(.88, .81, .73)), dens=1.0))
    cl = p_plain(lambda c: M.cloth(c, v['cloth']), dust=.25); tr = p_plain(lambda c: M.cloth(c, v['trous'], size=.10), mud=.6, y0=.40, y1=.85, dust=.25)
    sh = (m.leg < .5) & (m.headw < .75) & (np.abs(m.V[:, 0]) < .195) & (m.V[:, 1] > 1.21); out.append(MeshPart('shirt', m.submesh(sh, (.011, .009, -.012, -.022), (700, 330, 90, 20)), m.skinw(m.headw < .9), cl, dens=.6))
    hp = (m.V[:, 1] > .74) & (m.V[:, 1] < 1.02) & (m.arm < .2); out.append(MeshPart('hips', m.submesh(hp, .006, (420, 220, 60, None)), m.skinw(m.arm < .2), tr, dens=.4))
    wr = p_plain(lambda c: wraps(c, v['wrap']), mud=.85, y0=.02, y1=.38)
    for s in 'LR': out.append(m.sleeve(s, cl, r0=.088, r1=.044, grow=.10)); out.append(m.trousers(s, tr, r0=.105, rk=.090)); out.append(m.shin(s, wr, roll=.0035, off=.014, dens=.9))
    out += collar(m, p_plain(lambda c: M.cloth(c, (.62, .58, .49), weave='Fabric045', size=.1), dust=.2))
    lam = lambda n, **k: p_lames(n, v['plate'], LACE, trim=False, **k)
    out += cuirass(m, lam(6, pair=.050) if v['lame'] else p_okegawa(v['plate']), n=6 if v['lame'] else 5, step=.006 if v['lame'] else .004); out += straps(m, p_lac(v['plate'], .55, ()))
    out.append(m.shell('obi', (1.030, .976), (1.9 - 2 * np.pi, 1.9), lambda u, w: .031 + .004 * np.sin(np.pi * w), blend('Hips', 'Abdomen', .93, 1.0), p_plain(lambda c: tint(M.cloth(c, (.66, .61, .50), weave='Fabric045', size=.09), .86 + .14 * np.sin(2 * np.pi * (c.Y / c.hm * 3 + .1 * N(c, .25, 2)))), dust=.25), [29, 17, 9, None], [4, 3, 2, None], back=0, wrap=True, dens=.7, blur=(5, 4)))
    out += skirt(m, lam(4, mud=.3), n=4, panels=7, length=.275); out += kote(m, v['plate'], LACE, trim=False)
    out += suneate(m, v['plate'], LACE, y=(.455, .125), knee=0, n=3, span=.85); out += feet(m, (.70, .65, .54))
    out += headcloth(m, p_plain(lambda c: band(c, m, v), dust=.2)); out += jingasa(m, v['hat'], R=v['R'], H=v['H'], pointy=v['pointy'])
    ey = m.eye[0][1]; out.append(ribbon_cord('chincord', [(-.098, 1.668, .058), (-.086, 1.600, .070), (-.058, ey - .108, .105), (0, ey - .126, .140), (.058, ey - .108, .105), (.086, 1.600, .070), (.098, 1.668, .058)], .0042, rigid('Head')))
    out += spear((-.317, 1.688, 1.492), (.213, .174, .961), 'Wrist.R', kind=v['kind'], lac=(.20, .075, .05) if vid != 'C' else (.06, .045, .042))
    out += katana((.205, .955, .070), (.190, -.400, -.897), (0, 1, 0), 'Hips', blade=False, scab=True, length=.46, lac=(.055, .04, .038), pre='w', grip=(-.20, -.02), guard=.030, wid=.03)
    x = dict(A=(0., .270, 2.60, 2.06), B=(0., .24, 2.60, 2.02), C=(0., .28, 2.60, 2.08))[vid]
    out += banner(flag(v), x0=x[0], x1=x[1], y0=x[2], y1=x[3], key=v['key'], polew=.0105, woodp=p_plain(lambda c: M.wood(c, a=(.34, .21, .12)), dust=.2))
    return out


def wraps(c, a):
    """linen strips wound up the shin"""
    l = M.cloth(c, a, weave='Fabric045', size=.12, rot=True); p = .034; y = c.Y + .018 * np.sin(2 * np.pi * c.U) + c.U * p; f = (y / p) % 1; l['h'] += .0016 * f; l['a'] *= (1 - .45 * smooth(.14, 0, f))[..., None]; return l


def band(c, m, v):
    l = M.cloth(c, (.10, .095, .10), weave='Fabric045', size=.09); ey = m.eye[0][1]; y = c.pos[..., 1] + .55 * (.02 - c.pos[..., 2]).clip(0, .11); k = smooth(ey + .068, ey + .066, y); return over(l, M.cloth(c, (.84, .82, .77), weave='Fabric045', size=.09, team=1.), k)
