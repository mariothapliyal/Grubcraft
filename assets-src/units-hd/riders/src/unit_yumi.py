"""Yumi ashigaru: longbowman in a black hat and light riveted cuirass, indigo cloth, quiver at the right hip.
GAME_SKEL=<old yumi glb> python build_yumi.py OUT   (a unit file for the shared kit's build.py)"""
import numpy as np
import mats as M
from mats import tint, N
from core import MeshPart
from human import Man, eyes, p_skin, p_plain, katana, rigid
from armour import *
from samurai import skin_image, LACE
from yari import p_okegawa, wraps, band
import archery as A
MODEL = 'yumi-ashigaru'; OLD = '/mnt/project-files/assets-src/grubcraft/ember/yumi-ashigaru/yumi-ashigaru.glb'
VAR = {'A': dict(skin='middleage_asian_male/middleage_lightskinned_male_diffuse2.png', plate=(.058, .052, .052), hat=(.050, .044, .043), cloth=(.050, .080, .185), trous=(.048, .070, .145), wrap=(.62, .57, .47))}


def parts(vid):
    v = VAR[vid]; m = Man(vid, skin_image(v['skin'])); out = []
    hd = (m.headw > .5) & (m.V[:, 1] < 1.80); out.append(MeshPart('head', m.submesh(hd, 0., (2100, 850, 240, 40)), m.skinw(m.headw > .3), p_skin(m, eye=True, brow=.95, beard=.35, stubble=.6), dens=1.6)); out += eyes(m)
    for s, sx in (('L', 1), ('R', -1)): out.append(MeshPart('hand' + s, m.submesh((m.arm > .5) & (m.V[:, 0] * sx > .535), 0., (1150, 460, 90, 16)), m.skinw((m.arm > .5) & (m.V[:, 0] * sx > .5), k=4), p_skin(m, tan=(.88, .81, .73)), dens=1.0))
    cl = p_plain(lambda c: M.cloth(c, v['cloth']), dust=.25); tr = p_plain(lambda c: M.cloth(c, v['trous'], size=.10), mud=.6, y0=.40, y1=.85, dust=.25)
    sh = (m.leg < .5) & (m.headw < .75) & (np.abs(m.V[:, 0]) < .195) & (m.V[:, 1] > 1.21); out.append(MeshPart('shirt', m.submesh(sh, (.011, .009, -.012, -.022), (700, 330, 90, 20)), m.skinw(m.headw < .9), cl, dens=.6))
    hp = (m.V[:, 1] > .74) & (m.V[:, 1] < 1.02) & (m.arm < .2); out.append(MeshPart('hips', m.submesh(hp, .006, (420, 220, 60, None)), m.skinw(m.arm < .2), tr, dens=.4)); wr = p_plain(lambda c: wraps(c, v['wrap']), mud=.85, y0=.02, y1=.38)
    for s in 'LR': out.append(m.sleeve(s, cl, r0=.088, r1=.044, grow=.10)); out.append(m.trousers(s, tr, r0=.105, rk=.090)); out.append(m.shin(s, wr, lods=((15, 9), (10, 5), (6, 3), (4, 3)), roll=.0035, off=.014, dens=.9))
    out += collar(m, p_plain(lambda c: M.cloth(c, (.62, .58, .49), weave='Fabric045', size=.1), dust=.2)); out += cuirass(m, p_okegawa(v['plate']), n=5, step=.004); out += straps(m, p_lac(v['plate'], .55, ()))
    out.append(m.shell('obi', (1.030, .976), (1.9 - 2 * np.pi, 1.9), lambda u, w: .031 + .004 * np.sin(np.pi * w), blend('Hips', 'Abdomen', .93, 1.0), p_plain(lambda c: tint(M.cloth(c, (.80, .78, .73), weave='Fabric045', size=.09, team=1.), .86 + .14 * np.sin(2 * np.pi * (c.Y / c.hm * 3 + .1 * N(c, .25, 2)))), dust=.25), [29, 17, 9, None], [4, 3, 2, None], back=0, wrap=True, dens=.7, blur=(5, 4)))
    out += skirt(m, p_lames(3, v['plate'], LACE, trim=False, mud=.3), n=3, panels=7, length=.215); out += feet(m, (.70, .65, .54)); out += [p for p in kote(m, v['plate'], LACE, trim=False)]
    out += headcloth(m, p_plain(lambda c: band(c, m, v), dust=.2)); out += jingasa(m, v['hat'], R=.285, H=.120, pointy=1.2)
    ey = m.eye[0][1]; out.append(ribbon_cord('chincord', [(-.098, 1.668, .058), (-.086, 1.600, .070), (-.058, ey - .108, .105), (0, ey - .126, .140), (.058, ey - .108, .105), (.086, 1.600, .070), (.098, 1.668, .058)], .0042, rigid('Head')))
    out += katana((.205, .955, .070), (.190, -.400, -.897), (0, 1, 0), 'Hips', blade=False, scab=True, length=.46, lac=(.055, .04, .038), pre='w', grip=(-.20, -.02), guard=.030, wid=.03)
    out += A.ebira(rigid('Abdomen')); out += A.yumi((.531, 1.427, .112), (.996, .054, .066), (-.059, -.018, .998), rigid('Wrist.L'), rigid('BowString')); return out
