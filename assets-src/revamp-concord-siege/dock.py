"""Bone Belfry: the leaf now stops 7 degrees above level instead of 19 degrees below it, over a parapet that stands to 4.37 m. Only Bb_Attack changes."""
import json
import numpy as np
OLD, NEW = 109., 83.
def patch(path):
    b = bytearray(open(path, 'rb').read()); n = int.from_bytes(b[12:16], 'little'); j = json.loads(b[20:20 + n]); base = 28 + n
    a = next(a for a in j['animations'] if a['name'] == 'Bb_Attack'); i = next(i for i, x in enumerate(j['nodes']) if x.get('name') == 'Bridge'); s = next(a['samplers'][c['sampler']] for c in a['channels'] if c['target'] == dict(node=i, path='rotation')); A = j['accessors'][s['output']]; v = j['bufferViews'][A['bufferView']]
    q = np.frombuffer(b, '<f4', A['count'] * 4, base + v.get('byteOffset', 0) + A.get('byteOffset', 0)).reshape(-1, 4); assert abs(q[:, 1:3]).max() < 1e-4
    ang = np.degrees(2 * np.arctan2(q[:, 0], q[:, 3])) % 360 - 90; new = np.radians(ang * NEW / OLD + 90) / 2; print('leaf swing: was', ang.max().round(1), 'now', (ang.max() * NEW / OLD).round(1)); q[:, 0], q[:, 3] = np.sin(new), np.cos(new); open(path, 'wb').write(b)
