import sys; sys.path.insert(0,'.')
import numpy as np, body, poser, rmesh, copy
from hdlib import *
from PIL import Image
r = body.Rig()
base = dict(pelvis_T=(0, 0, 0), pelvis_rot=(0.04, 0, 0), spine=(0.0, -0.03, 0), neck=(0.0, 0), head=(0, 0),
         feet={1: dict(a=(0.12, 0.066, 0.03), yaw=0.18), -1: dict(a=(-0.12, 0.066, -0.02), yaw=-0.2)}, knee_pole=(0, 0, 1.0))
spear = dict(O=np.array([-0.24, 0.0, 0.18]), d=unit(np.array([0.03, 1.0, 0.02])))
sh = loft([spear['O'], spear['O'] + spear['d'] * 2.8], .0155, .0155, np.array([1, 0, 0.0]), cap0=.004, cap1=.004)
pt = Part('s', 'wood', sh); Vs, uv, T, _ = gen_part(pt, .02); T, _ = clean_orient(Vs, T)
ims = []
trials = [(-1.0, [30, 45, 40]), (1.0, [60, 50, 40]), (-1.0, [70, 55, 40])]
for k, (ts, ta) in enumerate(trials):
    poser.THUMB = {1: ts, -1: -ts}; poser.THUMB_ANG = ta; tr = dict(dpm=.055, npm=.035)
    P = copy.deepcopy(base); P['arms'] = {-1: dict(mode='grip', s=1.05, pole=(-0.5, -0.8, -0.35), **tr), 1: dict(mode='free', wrist=(0.2, 0.88, 0.04), pole=(0.5, -0.5, -0.9))}
    ps = poser.solve(r, P, spear)
    F = r.tris[r.keep[r.tris].all(1)]
    rmesh.render([(ps.V[r.vi], F, (.75, .55, .45)), (Vs, T, (.4, .25, .1))], ['h1', 'h2'], f'/tmp/claude-0/work/hand_{k}.png', res=400,
                 cams={'h1': ((-0.25, -0.8, 1.1), (-0.24, 0.18, 1.04), 85), 'h2': ((-1.0, 0.3, 1.1), (-0.24, 0.18, 1.04), 85)})
    ims.append(Image.open(f'/tmp/claude-0/work/hand_{k}.png'))
M = Image.new('RGB', (ims[0].width, sum(i.height for i in ims)))
y = 0
for i in ims: M.paste(i, (0, y)); y += i.height
M.save('/tmp/claude-0/work/hand_trials.png')
