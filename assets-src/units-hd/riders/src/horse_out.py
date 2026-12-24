"""The shared horse as a finished model: four levels on the rider rig with its clips, three coats. horse_out.py HORSEDIR OUT"""
import sys, os, shutil
import numpy as np
from glb import *; from lods import decimate
d, out = sys.argv[1:3]; os.makedirs(out, exist_ok=True); sk = Skeleton('/mnt/project-files/assets-src/grubcraft/ember/mounted-samurai/mounted-samurai.glb'); h = np.load(f'{d}/horse.npz')
m = dict(P=h['P'], N=h['N'], T=h['T'], U=h['U'], F=h['F'], W=full(sk, h['names'], h['W']))
for k, n in enumerate((10 ** 9, 3600, 1000, 420)):
    q = decimate(m, n); print(k, len(q['F'])); write(f'{out}/horse_lod{k}.glb', 'Horse', sk, q, clips=k == 0)
shutil.copy(f'{d}/horse_albedo_bay.png', f'{out}/albedo.png'); shutil.copy(f'{d}/horse_normal.png', f'{out}/normal.png'); shutil.copy(f'{d}/horse_orm.png', f'{out}/orm.png')
for c in ('bay', 'chestnut', 'grey', 'white'): shutil.copy(f'{d}/horse_albedo_{c}.png', f'{out}/albedo_{c}.png')

from PIL import Image as _I
n_ = _I.open(f'{sys.argv[2]}/albedo.png').size; _I.new('L', n_, 0).save(f'{sys.argv[2]}/team.png')  # no team colour on a bare horse
