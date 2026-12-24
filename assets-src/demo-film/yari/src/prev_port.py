"""python prev_port.py VARIANT POSE LOD out.png views   -- flat-colour Blender render (not the game), backfaces magenta"""
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np, rmesh
from samurai2 import build2
PAL = {'face': (.7, .5, .4), 'skin': (.7, .5, .4), 'lacquer': (.05, .05, .06), 'lacing': (.25, .2, .12), 'kimono': (.06, .1, .45), 'hakama': (.07, .12, .5),
       'leather': (.25, .15, .08), 'metal': (.35, .36, .4), 'hair': (.03, .03, .03), 'straw': (.6, .5, .28), 'tsuka': (.12, .1, .08), 'saya': (.05, .04, .04),
       'blade': (.7, .72, .75), 'eye': (.9, .9, .9), 'lame': (.07, .07, .08), 'brass': (.5, .4, .15), 'cord': (.3, .25, .15), 'tabi': (.72, .7, .62), 'banner': (.08, .13, .5),
       'nobori': (.08, .13, .5), 'wood': (.4, .27, .12), 'hat': (.1, .08, .06), 'band': (.8, .78, .7)}
v, pose, lod, out, views = int(sys.argv[1]), sys.argv[2], int(sys.argv[3]), sys.argv[4], sys.argv[5].split(',')
M, c = build2(v, pose, lod)
bad = [p.name for p in M.parts if not p.watertight()[0] or p.volume() <= 0]
print('tris', sum(len(p.F) for p in M.parts), 'unclosed', bad)
ms = [(p.V, p.F, PAL.get(p.mat, (.5, .5, .5))) for p in M.parts]
rmesh.CAMS.update({'headf': ((0, -1.1, 1.75), (0, 0, 1.55), 50), 'headb': ((0, 1.1, 1.75), (0, 0, 1.55), 50), 'heads': ((1.1, 0, 1.7), (0, 0, 1.55), 50), 'rh': ((-.75, -.95, 1.35), (-.27, -.2, 1.12), 55), 'rh2': ((-.95, .1, 1.2), (-.27, -.2, 1.12), 55), 'rh3': ((.2, -.9, 1.5), (-.27, -.2, 1.12), 55), 'upc': ((0.3, -1.6, 1.3), (-.1, 0, 1.15), 70)}); rmesh.render(ms, views, out, res=int(os.environ.get('RES', 420)))
