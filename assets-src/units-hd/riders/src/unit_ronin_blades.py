"""Ronin Blades: masterless swordsmen for hire. Sun-bleached sedge hat, ragged travelling cloak, iron cuirass and odd pieces of other men's armour; no banner.
python build_ronin.py blades OUT   (a unit file for the shared kit's build.py)"""
import numpy as np
import mats as M
from mats import L, over, tint, N
from core import MeshPart, Part, smooth
from human import Man, eyes, p_skin, p_plain, katana, rigid, SK, spline
from armour import *
from samurai import skin_image, LACE, CLIPS
from yari import wraps
from ronin_kit import *
MODEL = 'ronin-blades'; OLD = '/mnt/project-files/assets-src/grubcraft/ember/katana-samurai/katana-samurai.glb'
VAR = {'A': dict(skin='middleage_asian_male/middleage_lightskinned_male_diffuse2.png', cloth=(.27, .245, .20), trous=(.19, .140, .092), wrap=(.40, .35, .26), cloak=(.135, .165, .195))}


def parts(vid):
    v = VAR[vid]; m = Man(vid, skin_image(v['skin'])); out = body(m, v)
    out += cuirass(m, p_rusty((.115, .098, .085)), n=5, step=.004); out += straps(m, leather((.10, .058, .034))); out.append(sash(m))
    out += skirt(m, p_lames(4, (.20, .040, .028), (.42, .38, .31), trim=False, mud=.45, wear=1.), n=4, panels=6, length=.26, cover=.80)
    s = sode(m, p_lames(5, (.33, .050, .034), LACE, trim=False, wear=1.), n=5, L_=.205); out += [s[0]]                                              # one red shoulder guard, from a better suit
    out += [p for p in kote(m, (.075, .068, .062), (.30, .27, .22), trim=False, wear=1.)]; out += [p for p in suneate(m, (.095, .080, .070), (.30, .26, .20), trim=False, wear=1., y=(.462, .115), knee=0, mud=.9) if p.name.endswith('R')]
    out += feet(m, (.46, .40, .30)); out += topknot(m); out += sugegasa(m, R=.300, H=.135); out += cloak(m, v['cloak'], y1=.66)
    out += katana((-.669, 1.434, -.064), (.259, -.006, .966), (0, 1, 0), 'Wrist.R', pre='k', dens=1.15)
    out += katana((.267, .828, -.225), (.170, -.376, -.911), (0, 1, 0), 'Hips', blade=False, scab=True, length=.70, lac=(.050, .036, .028), pre='s', grip=(-.30, -.27))[2:]
    out += katana((.196, .975, .090), (.190, -.400, -.897), (0, 1, 0), 'Hips', blade=False, scab=True, length=.40, lac=(.13, .050, .030), pre='w', grip=(-.20, -.02), guard=.030, wid=.03); return out
