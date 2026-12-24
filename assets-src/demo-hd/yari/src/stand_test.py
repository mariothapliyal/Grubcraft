import sys; sys.path.insert(0,'.')
import numpy as np, body, poser, rmesh
from hdlib import *
r = body.Rig()
P = dict(pelvis_T=(0, -0.0, 0), pelvis_rot=(0.04, 0, 0), spine=(0.0, -0.03, 0), neck=(0.0, 0), head=(0, 0),
         feet={1: dict(a=(0.12, 0.066, 0.03), yaw=0.18), -1: dict(a=(-0.12, 0.066, -0.02), yaw=-0.2)},
         knee_pole=(0, 0, 1.0),
         arms={-1: dict(mode='grip', s=1.05, pole=(-0.5, -0.8, -0.35)), 1: dict(mode='free', wrist=(0.2, 0.88, 0.04), pole=(0.5, -0.5, -0.9))})
spear = dict(O=np.array([-0.24, 0.0, 0.18]), d=unit(np.array([0.03, 1.0, 0.02])))
ps = poser.solve(r, P, spear)
F = r.tris[r.keep[r.tris].all(1)]
Vv = ps.V[r.vi]
sh = loft([spear['O'], spear['O'] + spear['d'] * 2.8], .0155, .0155, np.array([1, 0, 0.0]), cap0=.004, cap1=.004)
from hdlib import Part, gen_part, clean_orient
pt = Part('s', 'wood', sh); Vs, uv, T, _ = gen_part(pt, .02); T, _ = clean_orient(Vs, T)
rmesh.render([(Vv, F, (.75, .55, .45)), (Vs, T, (.4, .25, .1))], ['front', 'side', 'hand'], '/tmp/claude-0/work/stand_body.png',
             cams={'front': ((0, -3.8, .95), (0, 0, .85), 50), 'side': ((3.8, 0, .95), (0, 0, .85), 50), 'hand': ((-0.2, -1.2, 1.0), (-0.22, 0.2, 0.95), 85)})
print(np.round(ps.arms[-1]['frame']['W'],3), np.round(ps.arms[-1]['frame']['E'],3))
