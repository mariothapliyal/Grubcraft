"""python fix_spear_feet.py IN.glb OUT.glb: F_Spear_Guard, F_Spear_Parry and F_Spear_Thrust were exported with the foot bones'
up and forward axes swapped (Z up). Turns those foot keys a quarter turn back; everything else is copied byte for byte."""
import sys, json, struct
import numpy as np
src, dst = sys.argv[1:]; d = bytearray(open(src, 'rb').read()); n = struct.unpack('<I', d[12:16])[0]; j = json.loads(d[20:20 + n]); base = 28 + n
use = {}
for a in j['animations']:
    for s in {c['sampler'] for c in a['channels']}: use.setdefault(a['samplers'][s]['output'], []).append(a['name'])
done = set(); h = 2 ** -.5
for a in j['animations']:
    if a['name'] not in ('F_Spear_Guard', 'F_Spear_Parry', 'F_Spear_Thrust'): continue
    for c in a['channels']:
        if j['nodes'][c['target']['node']]['name'] not in ('Foot.L', 'Foot.R') or c['target']['path'] not in ('translation', 'rotation'): continue
        i = a['samplers'][c['sampler']]['output']
        if i in done: continue
        assert set(use[i]) <= {'F_Spear_Guard', 'F_Spear_Parry', 'F_Spear_Thrust'}, use[i]
        A = j['accessors'][i]; v = j['bufferViews'][A['bufferView']]; assert A['componentType'] == 5126 and 'byteStride' not in v
        k = 3 if A['type'] == 'VEC3' else 4; x = np.frombuffer(d, '<f4', A['count'] * k, base + v.get('byteOffset', 0) + A.get('byteOffset', 0)).reshape(-1, k)
        if k == 3: y = np.stack([x[:, 0], x[:, 2], -x[:, 1]], 1)
        else: X, Y, Z, W = x.T; y = h * np.stack([X - W, Y + Z, Z - Y, W + X], 1)
        x.flags.writeable or x.setflags(write=True); x[:] = y; done.add(i)
open(dst, 'wb').write(d); print('fixed', len(done), 'tracks')
