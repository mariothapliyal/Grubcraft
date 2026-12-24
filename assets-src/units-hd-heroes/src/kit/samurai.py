"""Katana samurai: three variants for the game rig. A = the game's red-armoured samurai with gilt horns."""
import numpy as np
from PIL import Image
import mats as M
from mats import L, over, tint, N
from core import MeshPart, smooth
from human import Man, eyes, p_skin, p_plain, banner, katana, MHP, rigid, SK
from armour import *

FL = '/mnt/project-files/assets-src/grubcraft/fight-library/ember-men/ember-men-'
CLIPS = [(FL + 'moves-2.glb', n) for n in ('F_Katana_Idle', 'F_Walk', 'F_Jog', 'F_Katana_Block', 'F_Katana_Cut_A', 'F_Katana_Cut_B', 'F_Katana_Attack', 'F_Hit_Chest', 'F_Hit_Knockback', 'F_Death01')] + \
        [(FL + 'katana-3.glb', 'F_Katana_Blow_%d' % k) for k in range(1, 7)] + [(FL + 'reactions-1.glb', n) for n in ('F_Katana_Stagger', 'F_Katana_Hit_A', 'F_Katana_Hit_B', 'F_Katana_Death_A', 'F_Katana_Death_B', 'F_Death_Knees')]

MODEL = 'katana-samurai'; OLD = '/mnt/project-files/assets-src/grubcraft/ember/katana-samurai/katana-samurai.glb'          # its own 24 clips go into lod0

LACE = (.86, .84, .80)
VAR = {
    'A': dict(skin='middleage_asian_male/middleage_lightskinned_male_diffuse2.png', plate=(.42, .050, .036), helm=(.050, .045, .046), cloth=(.060, .068, .115), trous=(.052, .056, .085), wrap=(.060, .058, .066), crest='horns', mask=(.40, .045, .035), trim=True, sode=6, saya=(.05, .035, .035), sock=(.74, .70, .60), key=0),
    'B': dict(skin='young_asian_male/young_lightskinned_male_diffuse3.png', plate=(.36, .060, .040), helm=(.30, .045, .036), cloth=(.075, .070, .085), trous=(.17, .055, .045), wrap=(.50, .46, .37), crest='crescent', mask=None, trim=True, sode=5, saya=(.22, .04, .03), sock=(.70, .66, .56), key=1),
    'C': dict(skin='old_asian_male/old_lightskinned_male_diffuse2.png', plate=(.30, .036, .030), helm=(.055, .050, .050), cloth=(.42, .37, .28), trous=(.050, .054, .078), wrap=(.062, .058, .060), crest='blade', mask=(.045, .042, .044), trim=False, sode=6, saya=(.045, .045, .05), sock=(.18, .16, .15), key=2),
}


def skin_image(rel): return np.asarray(Image.open(f'{MHP}/skins/{rel}').convert('RGB'), float) / 255


def flag(cfg):
    def paint(c):
        l = M.cloth(c, (.86, .84, .80), weave='Fabric045', size=.10, team=1., fade=.12); k = M.mon(c, c.wm * .5, c.hm * .30, .078); l = over(l, {**M.cloth(c, (.78, .73, .62), weave='Fabric045', size=.10, fade=.1), 'h': l['h'] + .0002}, k)
        l = M.stitched(c, l, ('u0', 'u1', 'v1'), .009, a=(.7, .68, .63)); d = np.minimum(c.X, np.minimum(c.wm - c.X, c.hm - c.Y)); st = smooth(.5, 2.2, N(c, .12) + 1.6 * smooth(.10, 0, c.hm - c.Y)); l['a'] *= (1 - .13 * st)[..., None]; l['a'] *= (1 - .25 * smooth(.004, 0, d))[..., None]; return l
    return paint


def parts(vid):
    v = VAR[vid]; m = Man(vid, skin_image(v['skin'])); out = []; trim = v['trim']
    # body
    hd = (m.headw > .5) & (m.V[:, 1] < 1.735); out.append(MeshPart('head', m.submesh(hd, (0., 0., -.007, -.012) if v['mask'] else 0., (1900, 800, 220, 36)), m.skinw(m.headw > .3), p_skin(m, eye=True, brow=.95, beard=0. if v['mask'] else .9, stubble=.55), dens=1.5)); out += eyes(m)
    for s, sx in (('L', 1), ('R', -1)):
        out.append(MeshPart('hand' + s, m.submesh((m.arm > .5) & (m.V[:, 0] * sx > .535), 0., (1150, 460, 90, 16)), m.skinw((m.arm > .5) & (m.V[:, 0] * sx > .5), k=4), p_skin(m, tan=(.90, .84, .77)), dens=1.0))
    cl = p_plain(lambda c: M.cloth(c, v['cloth']), dust=.2); tr = p_plain(lambda c: M.cloth(c, v['trous'], size=.10), mud=.55, y0=.40, y1=.85, dust=.25)
    sh = (m.leg < .5) & (m.headw < .75) & (np.abs(m.V[:, 0]) < .195) & (m.V[:, 1] > 1.21); out.append(MeshPart('shirt', m.submesh(sh, (.011, .009, -.012, -.022), (700, 330, 90, 20)), m.skinw(m.headw < .9), cl, dens=.5))
    hp = (m.V[:, 1] > .74) & (m.V[:, 1] < 1.02) & (m.arm < .2); out.append(MeshPart('hips', m.submesh(hp, .006, (420, 220, 60, None)), m.skinw(m.arm < .2), tr, dens=.4))
    for s in 'LR':
        out.append(m.sleeve(s, cl, r0=.090, r1=.046, grow=.09)); out.append(m.trousers(s, tr, r0=.107)); out.append(m.shin(s, p_plain(lambda c: M.cloth(c, v['wrap'], weave='Fabric045', size=.12, rot=True), mud=.8, y0=.02, y1=.40), roll=.0035, dens=.8))
    out += collar(m, p_plain(lambda c: M.stitched(c, M.cloth(c, (.70, .66, .57) if vid != 'C' else (.10, .10, .14), weave='Fabric045', size=.1), ()), dust=.15))
    # armour
    lam = lambda n, **k: p_lames(n, v['plate'], LACE, trim=trim, **k)
    out += cuirass(m, lam(7, pair=.058)); out += straps(m, p_lac(v['plate'], .5, ()))
    out.append(m.shell('obi', (1.040, .972), (1.9 - 2 * np.pi, 1.9), lambda u, w: .031 + .004 * np.sin(np.pi * w), blend('Hips', 'Abdomen', .93, 1.0), p_plain(lambda c: obi(c, v)), [29, 17, 9, None], [4, 3, 2, None], back=0, wrap=True, dens=.8, blur=(5, 4)))
    out += skirt(m, lam(5, mud=.25)); out += kohire(m, lam(2)); out += haidate(m, lam(3, mud=.35)); out += sode(m, lam(v['sode']), n=v['sode'], L_=.041 * v['sode']); out += kote(m, v['helm'] if vid != 'B' else v['plate'], LACE, trim=trim); out += suneate(m, (.050, .046, .046), LACE, trim=trim, y=(.462, .115), knee=0); out += feet(m, v['sock'])
    out += kabuto(m, v['helm'], lam(5, pair=.045), trim=trim); out += crest(v['crest'])
    if v['mask']: out += menpo(m, v['mask'], lam(3, pair=.04), stache=(.10, .09, .085) if vid == 'A' else (.72, .70, .66))
    y = 1.655; out.append(ribbon_cord('chincord', [(-.108, y, .062), (-.094, 1.595, .072), (-.064, 1.538, .112), (0, 1.520, .150 if v['mask'] else .143), (.064, 1.538, .112), (.094, 1.595, .072), (.108, y, .062)], .0042, rigid('Head')))
    # weapons: drawn katana in the right hand, empty scabbard and short sword at the left hip (same lines as the old model)
    out += katana((-.669, 1.434, -.064), (.259, -.006, .966), (0, 1, 0), 'Wrist.R', pre='k', dens=1.15)
    out += katana((.267, .828, -.225), (.170, -.376, -.911), (0, 1, 0), 'Hips', blade=False, scab=True, length=.70, lac=v['saya'], pre='s', grip=(-.30, -.27))[2:]
    out += katana((.196, .975, .090), (.190, -.400, -.897), (0, 1, 0), 'Hips', blade=False, scab=True, length=.40, lac=v['saya'], pre='w', grip=(-.20, -.02), guard=.030, wid=.03)
    x = dict(A=(0., .285, 2.60, 2.06), B=(0., .25, 2.60, 2.02), C=(0., .29, 2.60, 2.04))[vid]
    out += banner(flag(v), x0=x[0], x1=x[1], y0=x[2], y1=x[3], key=v['key'], nob=vid == 'C')
    return out


def obi(c, v):
    l = M.cloth(c, (.80, .77, .72), weave='Fabric045', size=.09, team=1.); w = np.sin(2 * np.pi * (c.Y / c.hm * 3 + .12 * N(c, .25, 2))); l['h'] += .0016 * w; return tint(l, .86 + .16 * w)
