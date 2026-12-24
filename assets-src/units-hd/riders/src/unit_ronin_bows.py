"""Ronin Bows: masterless archers for hire. Sedge hat, straw rain cape, leather cuirass, one odd forearm guard; no banner.
python build_ronin.py bows OUT   (a unit file for the shared kit's build.py)"""
import numpy as np
import mats as M
from human import Man, katana, rigid
from armour import *
from samurai import skin_image, LACE
from ronin_kit import *
import archery as A
MODEL = 'ronin-bows'; OLD = '/mnt/project-files/assets-src/grubcraft/ember/yumi-ashigaru/yumi-ashigaru.glb'
VAR = {'A': dict(skin='old_asian_male/old_lightskinned_male_diffuse2.png', cloth=(.13, .165, .155), trous=(.25, .215, .165), wrap=(.30, .25, .18), cloak=None)}


def parts(vid):
    v = VAR[vid]; m = Man(vid, skin_image(v['skin'])); out = body(m, v)
    out += cuirass(m, leather((.135, .078, .046), bands=4), n=4, step=.005); out += straps(m, leather((.075, .045, .028))); out.append(sash(m))
    out += skirt(m, p_lames(3, (.075, .062, .055), (.40, .36, .29), trim=False, mud=.45, wear=1.), n=3, panels=5, length=.20, cover=.78); out += feet(m, (.42, .36, .27))
    out += [p for p in kote(m, (.23, .045, .030), LACE, trim=False, wear=1.) if p.name.endswith('L')]; out += topknot(m); out += sugegasa(m, R=.285, H=.150, a=(.44, .35, .20)); out += mino(m)
    out += katana((.205, .955, .070), (.190, -.400, -.897), (0, 1, 0), 'Hips', blade=False, scab=True, length=.46, lac=(.13, .050, .030), pre='w', grip=(-.20, -.02), guard=.030, wid=.03)
    out += A.ebira(rigid('Abdomen')); out += A.yumi((.531, 1.427, .112), (.996, .054, .066), (-.059, -.018, .998), rigid('Wrist.L'), rigid('BowString')); return out
