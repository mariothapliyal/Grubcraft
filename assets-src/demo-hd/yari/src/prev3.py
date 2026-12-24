import sys; sys.path.insert(0,'.')
import numpy as np, yari2, assemble as A, rmesh
names=sys.argv[1].split(','); out=sys.argv[2]; views=sys.argv[3].split(',')
cfg = yari2.VARIANTS['A']|dict(shape=[], height=1.62)
parts, ps = yari2.build_parts(cfg, 'stand'); A.pack(parts)
meshes,h=A.build_lod(parts,0,ps)
ms=[(V,T,(.5,.5,.6)) for p,V,uv,T in meshes if any(p.name.startswith(n) for n in names)]
rmesh.render(ms, views, out, res=520, cams={'frontc': ((0, -1.7, 1.25), (0, 0, 1.12), 85),'sidec': ((1.7, 0, 1.25), (0, 0, 1.12), 85),'backc': ((0, 1.7, 1.25), (0, 0, 1.12), 85),'headb': ((0, 1.0, 1.9), (0, 0, 1.6), 40),'headf': ((0, -1.0, 1.9), (0, 0, 1.6), 40),'topc':((0,-.8,2.4),(0,0,1.2),60)})
