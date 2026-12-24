"""The horse alone on the Mounted Samurai's rig, for checks. horse_glb.py HORSEDIR COAT"""
import sys, shutil
import numpy as np
from glb import *
d, coat = sys.argv[1:3]; sk = Skeleton('/mnt/project-files/assets-src/grubcraft/ember/mounted-samurai/mounted-samurai.glb'); h = np.load(f'{d}/horse.npz')
write(f'{d}/horse_{coat}.glb', 'Horse', sk, dict(P=h['P'], N=h['N'], T=h['T'], U=h['U'], F=h['F'], W=full(sk, h['names'], h['W'])), clips=True, tex=(f'horse_albedo_{coat}.png', 'horse_normal.png', 'horse_orm.png'))
