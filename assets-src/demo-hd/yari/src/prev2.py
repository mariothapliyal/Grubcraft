import sys; sys.path.insert(0,'.')
import numpy as np, yari2, assemble as A, rmesh
v = sys.argv[1]; pose = sys.argv[2]; lod = int(sys.argv[3]); out = sys.argv[4]; views = sys.argv[5].split(',') if len(sys.argv) > 5 else ['front', 'back', 'top']
cfg = yari2.VARIANTS[v]|dict(shape=[('universal-male-young-minmuscle-averageweight',1.0),('universal-male-young-averagemuscle-minweight',.8)], height=1.64)
parts, ps = yari2.build_parts(cfg, pose)
rects, d = A.pack(parts); print('density', round(d))
meshes, h = A.build_lod(parts, lod, ps); print('tris', A.count(meshes)); print('unclosed', A.check_closed(meshes))
PAL = {'skin': (.75, .52, .4), 'cloth:kimono': (.1, .17, .4), 'cloth:sleeve': (.12, .2, .45), 'cloth:legs': (.45, .4, .3), 'cloth:tabi': (.8, .8, .75), 'plate': (.12, .1, .1), 'hair': (.04, .03, .03), 'cloth:band': (.8, .78, .7), 'lacquer': (.07, .06, .07), 'lamellae': (.35, .08, .06),
       'kote': (.25, .25, .3), 'iron:plate': (.4, .42, .46), 'straw': (.65, .55, .3), 'hat': (.08, .08, .09), 'cord': (.8, .7, .3), 'wood': (.4, .27, .12), 'iron:plain': (.3, .3, .32), 'iron:blade': (.7, .72, .75)}
ms = []
for p, V, uv, T in meshes:
    ms.append((V, T, PAL.get(p.mat, PAL.get(p.mat.split(':')[0], (.5, .5, .5)))))
rmesh.render(ms, views, out, res=520, cams={'front': ((0, -3.3, 1.0), (0, 0, .82), 50), 'back': ((0, 3.3, 1.0), (0, 0, .82), 50), 'top': ((0, -2.0, 3.6), (0, 0, .8), 50), 'side': ((3.3, 0, 1.0), (0, 0, .82), 50),
            'frontc': ((0, -1.7, 1.25), (0, 0, 1.12), 85), 'sidec': ((1.7, 0, 1.25), (0, 0, 1.12), 85)})
